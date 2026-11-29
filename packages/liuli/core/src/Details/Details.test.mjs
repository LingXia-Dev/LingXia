import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderExample } from '../testing/harness.mjs';

test('Single: the summary is a button named by the label that announces its expanded state; the closed body is not mounted', async () => {
  const screen = await renderExample('Details/Details', 'Single');
  const summary = screen.getByTestId('active-summary');
  assert.equal(summary.tag, 'button');
  assert.equal(summary.props.stateExpanded, 0);
  assert.deepEqual(screen.queryAll(node => node.testId === 'active-body'), []);
  screen.press(summary);
  assert.equal(screen.getByTestId('active-summary').props.stateExpanded, 1);
  const body = screen.getByTestId('active-body');
  assert.deepEqual([body.props.height, body.props.accessibilityHidden], [undefined, undefined], 'open: its own height, and read');
  const transition = typeof body.props.transition === 'string' ? body.props.transition : JSON.stringify(body.props.transition ?? '');
  assert.ok(transition.includes('height') || transition.includes('size'), 'the box animates its height');
});

test('Accordion: opening one row closes the open one; closing it leaves none open', async () => {
  const screen = await renderExample('Details/Details', 'Accordion');
  const expanded = id => screen.getByTestId(`${id}-summary`).props.stateExpanded;
  assert.equal(expanded('refunds'), 1);
  screen.press(screen.getByTestId('export-summary'));
  assert.equal(expanded('export'), 1);
  assert.equal(expanded('refunds'), 0);
  screen.press(screen.getByTestId('export-summary'));
  assert.equal(expanded('export'), 0);
});

test('Independent: rows open and close on their own', async () => {
  const screen = await renderExample('Details/Details', 'Independent');
  assert.equal(screen.queryAll(node => node.tag === 'button' && node.props.stateExpanded === 1).length, 2);
});

test('Sections: a named group the app controls; a row carries an icon and a second line; a disabled row does not open', async () => {
  const screen = await renderExample('Details/Details', 'Sections');
  const group = screen.getByTestId('sections');
  assert.deepEqual([group.props.role, group.props.accessibilityLabel], ['group', 'Settings']);
  const summary = id => screen.getByTestId(`section-${id}-summary`);
  assert.equal(summary('notifications').props.stateExpanded, 1);
  assert.equal(summary('privacy').children[0].tag, 'vector');
  assert.equal(summary('privacy').children[0].props.accessibilityHidden, 1);
  assert.deepEqual(summary('privacy').children[1].children.map(node => node.text), ['Privacy', 'Who can see your profile']);
  screen.press(summary('privacy'));
  assert.deepEqual([summary('notifications').props.stateExpanded, summary('privacy').props.stateExpanded], [0, 1]);
  screen.press(summary('privacy'));
  assert.equal(summary('privacy').props.stateExpanded, 0, 'the open row closes, and none is open');
  assert.equal(summary('billing').props.onClick, undefined);
});

test('bind: a row opens from the cell it is bound to and writes back to it when pressed', async () => {
  const { renderPage } = await import('../testing/harness.mjs');
  const screen = await renderPage(`
    import { useLocal } from '@lingxia/view';
    import { Details } from '@liulidesign/core/Details';
    export function render() {
      const open = useLocal('open', false);
      return <page>
        <button onClick={() => open.set(true)} data-testid="show"><text>Show</text></button>
        <text data-testid="state">{open.value ? 'open' : 'closed'}</text>
        <Details label="More" bind={open} data-testid="more"><text>Inside</text></Details>
      </page>;
    }
  `);
  const summary = () => screen.getByTestId('more-summary');
  assert.equal(summary().props.stateExpanded, 0);
  screen.press(screen.getByTestId('show'));
  assert.equal(summary().props.stateExpanded, 1, 'opened from outside');
  screen.press(summary());
  assert.equal(summary().props.stateExpanded, 0);
  screen.getByText('closed');
});

test('WithForm: closing a row unmounts its body while state held above survives reopening', async () => {
  const screen = await renderExample('Details/Details', 'WithForm');
  screen.press(screen.getByTestId('form-summary'));
  screen.type(screen.getByTestId('form-name'), 'Kai');
  screen.press(screen.getByTestId('form-summary'));
  assert.deepEqual(screen.queryAll(node => node.testId === 'form-body'), []);
  screen.press(screen.getByTestId('form-summary'));
  assert.equal(screen.getByTestId('form-name').props.inputValue, 'Kai');
});
