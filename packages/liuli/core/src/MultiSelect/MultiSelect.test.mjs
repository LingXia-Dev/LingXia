import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample, renderPage } from '../testing/harness.mjs';

const tokens = screen => screen.queryAll(node => node.testId?.startsWith('labels-token-') && !node.testId.endsWith('-remove')).map(textOf);

test('Labels: the chosen options are tokens in a group named by the label; a token\'s button removes it', async () => {
  const screen = await renderExample('MultiSelect/MultiSelect', 'Labels');
  const box = screen.getByTestId('labels');
  assert.deepEqual([box.props.role, box.props.ariaLabel], ['group', 'Labels']);
  assert.deepEqual(tokens(screen), ['Travel', 'Recipes']);
  const remove = screen.getByTestId('labels-token-travel-remove');
  assert.equal(remove.props.ariaLabel, 'Remove Travel');
  screen.press(remove);
  assert.deepEqual(tokens(screen), ['Recipes']);
});

test('Labels: the list checks options, stays open, and keeps the options\' order', async () => {
  const screen = await renderExample('MultiSelect/MultiSelect', 'Labels');
  const add = screen.getByTestId('labels-add');
  assert.equal(add.props.ariaLabel, 'Add a label');
  screen.press(add);
  const item = id => screen.getByTestId(`labels-${id}`);
  assert.deepEqual([item('travel').props.role, item('travel').props.ariaChecked, item('archive').props.enabled], ['menuitemcheckbox', 1, 0]);
  screen.press(item('work'));
  assert.equal(screen.queryAll(node => node.props.role === 'menu').length, 1, 'still open');
  assert.deepEqual(tokens(screen), ['Travel', 'Work', 'Recipes']);
});

test('Empty: a placeholder holds the place, and the error colours the boundary', async () => {
  const box = (await renderExample('MultiSelect/MultiSelect', 'Empty')).getByTestId('teams');
  assert.deepEqual([textOf(box.children[0]), box.props.borderColor], ['No teams yet', 'danger']);
});

test('a chosen option that is disabled keeps its token, with no way to remove it', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { MultiSelect } from '@liulidesign/core/MultiSelect';
    export function render() {
      const chosen = useLocal(['archive', 'travel']);
      return <page><MultiSelect label="Labels" bind={chosen} addLabel="Add a label" data-testid="labels" items={[
        { value: 'travel', label: 'Travel' }, { value: 'archive', label: 'Archive', disabled: true },
      ]} /></page>;
    }
  `);
  assert.equal(screen.getByTestId('labels-token-archive-remove').props.onClick, undefined, 'a disabled choice cannot be removed');
  assert.ok(screen.getByTestId('labels-token-travel-remove').props.onClick);
});

test('Team: past three tokens the rest are counted, named for assistive tech', async () => {
  const screen = await renderExample('MultiSelect/MultiSelect', 'Team');
  assert.deepEqual(screen.queryAll(node => /^team-token-[a-z]+$/.test(node.testId ?? '')).map(node => node.testId), ['team-token-ana', 'team-token-chen', 'team-token-eli']);
  const more = screen.getByTestId('team-more');
  assert.deepEqual([more.text, more.props.ariaLabel], ['+2', '2 more']);
});

test('Team: the search narrows the list by name; select all reaches only the options listed, half-checked while some are chosen', async () => {
  const screen = await renderExample('MultiSelect/MultiSelect', 'Team');
  const listed = () => screen.queryAll(node => node.props.role === 'menuitemcheckbox').map(node => node.props.ariaLabel);
  const chosen = () => screen.queryAll(node => /^team-token-[a-z-]+$/.test(node.testId ?? '') && !node.testId.endsWith('-remove')).length + Number((screen.queryAll(node => node.testId === 'team-more')[0]?.text ?? '+0').slice(1));
  screen.press(screen.getByTestId('team-add'));
  screen.type(screen.getByTestId('team-search'), 'an');
  assert.deepEqual(listed(), ['Select all', 'Ana Lima', 'Hana Ito']);
  assert.equal(screen.getByTestId('team-all').props.ariaChecked, 1, 'both listed are chosen');
  screen.type(screen.getByTestId('team-search'), 'o');
  assert.deepEqual(listed(), ['Select all', 'Ben Ortiz', 'Eli Novak', 'Gus Moreau', 'Hana Ito']);
  assert.equal(screen.getByTestId('team-all').props.mixed, 1, 'some listed are chosen');
  screen.press(screen.getByTestId('team-all'));
  assert.equal(chosen(), 6, 'every listed one chosen, the others kept');
  screen.press(screen.getByTestId('team-all'));
  assert.equal(chosen(), 2, 'the listed ones cleared: Ana and Chen stay');
});

test('a chosen value no option names yet (still loading, archived) survives toggling the others, kept after them', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { MultiSelect } from '@liulidesign/core/MultiSelect';
    export function render() {
      const chosen = useLocal(['gone', 'travel']);
      return <page><MultiSelect label="Labels" bind={chosen} addLabel="Add a label" data-testid="labels" items={[
        { value: 'work', label: 'Work' }, { value: 'travel', label: 'Travel' },
      ]} /><text data-testid="chosen">{chosen.value.join(', ')}</text></page>;
    }
  `);
  screen.press(screen.getByTestId('labels-add'));
  screen.press(screen.getByTestId('labels-work'));
  assert.equal(textOf(screen.getByTestId('chosen')), 'work, travel, gone');
  screen.press(screen.getByTestId('labels-token-travel-remove'));
  assert.equal(textOf(screen.getByTestId('chosen')), 'work, gone');
});
