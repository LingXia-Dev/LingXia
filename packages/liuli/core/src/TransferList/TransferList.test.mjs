import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

const desk = { env: { sizeClass: 'regular', viewport: { width: 1100, height: 900 } } };
const zh = { env: { language: 'zh-CN' } };
const said = screen => textOf(screen.getByTestId('said'));
const count = (screen, side) => textOf(screen.getByTestId(`members-${side}-count`));
const tick = (screen, side, value, on = true) => screen.toggle(screen.getByTestId(`members-${side}-${value}`), on);
const move = (screen, which) => screen.getByTestId(`members-${which}`);
const has = (screen, side, value) => screen.queryAll(node => node.testId === `members-${side}-${value}`).length === 1;

test('Members: checked items move across in the items\' order, the arrow says how many, and the checks clear', async () => {
  const screen = await renderExample('TransferList/TransferList', 'Members');
  assert.equal(screen.getByTestId('members').props.ariaLabel, 'Project members');
  assert.deepEqual([count(screen, 'source'), count(screen, 'target')], ['6 items', '2 items']);
  assert.equal(move(screen, 'add').props.enabled, 0, 'nothing checked, nothing to move');
  tick(screen, 'source', 'dara');
  tick(screen, 'source', 'ana');
  assert.equal(count(screen, 'source'), '2 of 6 checked');
  assert.equal(move(screen, 'add').props.ariaLabel, 'Move 2 items to On the project');
  screen.press(move(screen, 'add'));
  assert.equal(said(screen), 'On the project: ana, chen, dara, gus');
  assert.ok(has(screen, 'target', 'ana') && !has(screen, 'source', 'ana'));
  assert.equal(count(screen, 'source'), '4 items');
});

test('Members: a check a search hides is kept, "Select all" reaches only what is shown, and both move', async () => {
  const screen = await renderExample('TransferList/TransferList', 'Members');
  tick(screen, 'source', 'ana');
  screen.type(screen.getByTestId('members-source-search'), 'OK');
  assert.ok(has(screen, 'source', 'ben') && !has(screen, 'source', 'ana'), 'the search narrows by label, case ignored');
  tick(screen, 'source', 'all');
  assert.equal(count(screen, 'source'), '2 of 6 checked');
  screen.type(screen.getByTestId('members-source-search'), 'zebra');
  assert.ok(screen.getByText('No matches'));
  screen.press(move(screen, 'add'));
  assert.equal(said(screen), 'On the project: ana, ben, chen, gus');
});

test('Members: a disabled item stays on its side through "Select all" and a move', async () => {
  const screen = await renderExample('TransferList/TransferList', 'Members');
  tick(screen, 'target', 'all');
  assert.equal(move(screen, 'remove').props.ariaLabel, 'Move 1 item to Available');
  screen.press(move(screen, 'remove'));
  assert.equal(said(screen), 'On the project: gus');
});

test('the panes sit side by side on a wide screen with arrows across, stacked on a phone with arrows down and up; words follow the page language', async () => {
  const glyphOf = (screen, which) => JSON.stringify(screen.queryAll(node => node.tag === 'vector' && node.parent?.testId === `members-${which}`)[0]?.props.vectorSource ?? null);
  const phone = await renderExample('TransferList/TransferList', 'Members');
  const wide = await renderExample('TransferList/TransferList', 'Members', desk);
  assert.equal(wide.getByTestId('members').props.flexDirection, 'row');
  assert.notEqual(phone.getByTestId('members').props.flexDirection, 'row');
  assert.notEqual(glyphOf(phone, 'add'), glyphOf(wide, 'add'));
  const cn = await renderExample('TransferList/TransferList', 'Columns', zh);
  assert.ok(cn.getByText('2 项'));
  assert.equal(cn.getByTestId('columns-add').props.ariaLabel, '移到Shown');
  assert.throws(() => cn.getByTestId('columns-source-search'));
});
