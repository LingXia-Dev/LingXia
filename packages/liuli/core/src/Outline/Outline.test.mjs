import { test } from 'node:test';
import assert from 'node:assert/strict';
import { textOf } from '@lingxia/view/testing/wire';
import { renderExample } from '../testing/harness.mjs';

// A row's text colour: the accent marks the heading being read.
const tint = (screen, id) => screen.getByTestId(`outline-${id}`).children[0].props.color;

const zh = { env: { language: 'zh-CN' } };

test('OnThisPage: a group named by its title, one button per heading; a press tints it', async () => {
  const screen = await renderExample('Outline/Outline', 'OnThisPage');
  const outline = screen.getByTestId('outline');
  assert.deepEqual([outline.props.role, outline.props.ariaLabel], ['group', 'On this page']);
  assert.equal(screen.queryAll(node => node.tag === 'button').length, 4);
  screen.press(screen.getByTestId('outline-accounts'));
  assert.equal(tint(screen, 'accounts'), 'accent');
  assert.notEqual(tint(screen, 'first-day'), 'accent');
});

test('OnThisPage: the tint follows the heading the scroll reports on top', async () => {
  const screen = await renderExample('Outline/Outline', 'OnThisPage');
  screen.visible(screen.getByTestId('page'), [{ id: 'first-month', ratio: 1, top: 0 }]);
  assert.equal(tint(screen, 'first-month'), 'accent');
  assert.notEqual(tint(screen, 'first-day'), 'accent');
});

test('Progress: a status is said in words and its mark is hidden; an empty heading reads as untitled; words follow the page language', async () => {
  const label = node => node.props.ariaLabel;
  const en = await renderExample('Outline/Outline', 'Progress');
  for (const name of ['Your first day, done', 'Your first week, in progress', 'Accounts to request, locked']) assert.equal(en.queryAll(node => label(node) === name).length, 1, name);
  for (const mark of ['✓', '●', '○']) assert.equal(en.queryAll(node => node.tag === 'text' && textOf(node) === mark)[0].props.ariaHidden, 1, mark);
  assert.ok(en.getByText('(Untitled)'));
  const cn = await renderExample('Outline/Outline', 'Progress', zh);
  assert.equal(cn.getByTestId('course').props.ariaLabel, '目录');
  assert.equal(cn.queryAll(node => label(node) === 'Accounts to request，未解锁').length, 1);
});
