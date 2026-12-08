import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { described, renderExample, renderPage } from '../testing/harness.mjs';
// Wire props arrive decoded, built in the page's realm; this copies them into the test's.
const wire = value => JSON.parse(typeof value === 'string' ? value : JSON.stringify(value));

const box = (screen, id) => screen.getByTestId(id);
const isOn = node => node.props.checked === 1 || node.props.dataState === 'on' || JSON.stringify(node.props).includes('"checked"');

test('Notifications: a group named by its question; each option is its own checkbox; the value is the chosen list in the options\' order', async () => {
  const screen = await renderExample('CheckboxList/CheckboxList', 'Notifications');
  const group = box(screen, 'topics');
  assert.equal(group.props.role, 'group');
  assert.equal(group.props.ariaLabel, 'Notify me about');
  const question = group.parent.children[0];
  assert.deepEqual([textOf(question), question.props.ariaHidden], ['Notify me about', 1], 'the question is read once, as the group\'s name');
  const mentions = box(screen, 'topics-mentions');
  assert.equal(mentions.tag, 'checkbox');
  assert.equal(mentions.props.ariaLabel, 'Mentions');
  assert.deepEqual(described(screen, mentions), ['When someone names you in a note.']);
  assert.equal(textOf(box(screen, 'chosen')), 'mentions');
  screen.toggle(box(screen, 'topics-digest'), true);
  screen.toggle(box(screen, 'topics-comments'), true);
  assert.equal(textOf(box(screen, 'chosen')), 'mentions, comments, digest', 'in the options\' order, not the order chosen');
  screen.toggle(box(screen, 'topics-mentions'), false);
  assert.equal(textOf(box(screen, 'chosen')), 'comments, digest');
});

test('AtLeastOne: the group\'s help text and its status are its description; the status goes once the choice stands', async () => {
  const screen = await renderExample('CheckboxList/CheckboxList', 'AtLeastOne');
  const group = () => box(screen, 'days');
  assert.deepEqual(described(screen, group()), ['We book a desk for each day you choose.', 'Choose at least one day.']);
  assert.equal(textOf(group().parent.children[0]), 'Office days *');
  screen.toggle(box(screen, 'days-wed'), true);
  assert.deepEqual(described(screen, group()), ['We book a desk for each day you choose.']);
});

test('WithUnavailable and StateDisabled: one option, or all of them, take no press', async () => {
  const screen = await renderExample('CheckboxList/CheckboxList', 'WithUnavailable');
  assert.equal(box(screen, 'toppings-anchovies').props.enabled, 0);
  assert.notEqual(box(screen, 'toppings-olives').props.enabled, 0);
  assert.deepEqual(described(screen, box(screen, 'toppings-anchovies')), ['Sold out today.']);
  const disabled = await renderExample('CheckboxList/CheckboxList', 'StateDisabled');
  assert.deepEqual(['disabled-mentions', 'disabled-comments'].map(id => box(disabled, id).props.enabled), [0, 0]);
});

test('Sizes: the options take the list\'s size', async () => {
  const screen = await renderExample('CheckboxList/CheckboxList', 'Sizes');
  // Each size's box in `em` of its label's type: 16 and 24 pt at the default type.
  const boxSize = id => { const { width, fontSize } = box(screen, id).children[0].children[0].children[1].props; return Math.round(width[1] * fontSize); };
  assert.deepEqual([boxSize('small-a'), boxSize('large-a')], [16, 24]);
});

test('SelectAll: a dash while some are chosen; a press chooses all, the next clears all', async () => {
  const screen = await renderExample('CheckboxList/CheckboxList', 'SelectAll');
  const all = () => screen.getByTestId('export-all');
  const state = () => wire(all().props.dataAttributes).state;
  assert.equal(state(), 'mixed');
  screen.toggle(all(), true);
  assert.equal(state(), 'on');
  assert.equal(wire(screen.getByTestId('export-garden').props.dataAttributes).state, 'on');
  screen.toggle(all(), false);
  assert.equal(state(), 'off');
});

test('WithEndContent: an option\'s end content shares its label\'s line, never gives way, and is read after the label', async () => {
  const screen = await renderExample('CheckboxList/CheckboxList', 'WithEndContent');
  const notes = box(screen, 'backup-notes');
  assert.equal(notes.props.ariaLabel, 'Notes');
  assert.deepEqual(described(screen, notes), ['18 MB']);
  const size = screen.queryAll(node => node.tag === 'text' && node.text === '18 MB')[0];
  const end = size.parent;
  assert.equal(end.props.shrink, 0, 'the size never gives way');
  assert.equal(end.parent.children[0].text, 'Notes', 'it shares the label\'s line');
  assert.equal(end.parent.props.flexDirection, 'row');
});

test('Divided: the box for all is ruled off like an option, in the same list', async () => {
  const screen = await renderExample('CheckboxList/CheckboxList', 'Divided');
  assert.equal(box(screen, 'alerts-all').parent.parent, box(screen, 'alerts-sign-in').parent.parent);
});

test('readOnly: every box, the one for all included, is read-only, not disabled', async () => {
  const screen = await renderPage(`
    import { CheckboxList } from '@liulidesign/core/CheckboxList';
    import { useLocal } from '@lingxia/view';
    export function render() {
      const chosen = useLocal(['a']);
      return <page><CheckboxList label="Plan" bind={chosen} hasSelectAll readOnly data-testid="l"
        items={[{ value: 'a', label: 'A' }, { value: 'b', label: 'B' }]} /></page>;
    }`);
  for (const id of ['l-all', 'l-a', 'l-b']) {
    assert.deepEqual([box(screen, id).props.readOnly, box(screen, id).props.enabled], [1, undefined], id);
  }
});

test('a chosen value no option names (still loading, archived) survives a toggle and select all, kept after the options', async () => {
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { CheckboxList } from '@liulidesign/core/CheckboxList';
    export function render() {
      const chosen = useLocal(['gone', 'b']);
      return <page><CheckboxList label="Topics" bind={chosen} hasSelectAll data-testid="topics" items={[
        { value: 'a', label: 'Alpha' }, { value: 'b', label: 'Beta' },
      ]} /><text data-testid="chosen">{chosen.value.join(', ')}</text></page>;
    }
  `);
  screen.toggle(box(screen, 'topics-a'), true);
  assert.equal(textOf(box(screen, 'chosen')), 'a, b, gone');
  screen.toggle(box(screen, 'topics-all'), false);
  assert.equal(textOf(box(screen, 'chosen')), 'gone', 'clearing all clears only the options shown');
});

test('in a FormLayout with marks="optional" the group is marked, not each of its options', async () => {
  const screen = await renderPage(`
    import { CheckboxList } from '@liulidesign/core/CheckboxList';
    import { FormLayout } from '@liulidesign/core/FormLayout';
    export function render() {
      return <page><FormLayout marks="optional"><CheckboxList label="Topics" value={[]} onChange={() => {}} data-testid="topics" items={[{ value: 'a', label: 'Alpha' }]} /></FormLayout></page>;
    }
  `);
  assert.deepEqual(described(screen, box(screen, 'topics')), ['optional']);
  assert.deepEqual([described(screen, box(screen, 'topics-a')), textOf(box(screen, 'topics-a')).includes('optional')], [[], false]);
});
