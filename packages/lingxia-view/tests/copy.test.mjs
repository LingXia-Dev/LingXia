import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, dispatch, describe } from '../src/internal.js';
import { copy } from '../src/index.js';
import { copied } from '../src/runtime/clipboard.js';
import { rendered } from './support/wire.mjs';

/** A press of a button that copies `content`: what the host was asked for, and how the promise settled. */
function pressed(t, content) {
  const asked = [], settled = [];
  let refused = 0;
  globalThis.__lingxiaCopy = (...args) => asked.push(args);
  globalThis.__lingxiaCopyRefused = () => { refused++; };
  t.after(() => { delete globalThis.__lingxiaCopy; delete globalThis.__lingxiaCopyRefused; });
  const page = () => h('button', { onClick: () => { copy(content).then(() => settled.push('copied'), error => settled.push(`${error.code} ${error.message}`)); } }, 'Copy');
  assert.equal(dispatch(rendered(page).props.onClick), true);
  return { asked, settled, refused: () => refused };
}
const turns = async () => { for (let i = 0; i < 4; i++) await Promise.resolve(); };

test('copy hands the text and its html to the host and settles with what the host says', async t => {
  const { asked, settled } = pressed(t, { text: 'run', html: '<b>run</b>' });
  assert.deepEqual(asked, [['run', '<b>run</b>']]);
  await turns();
  assert.deepEqual(settled, [], 'not before the clipboard has it');
  copied(1, true);
  await turns();
  assert.deepEqual(settled, ['copied']);
  const refused = pressed(t, 'npm run build');
  assert.deepEqual(refused.asked, [['npm run build']]);
  copied(1, false);
  await turns();
  assert.deepEqual(refused.settled, ['E_INTERNAL copy: the system clipboard did not take it']);
});

test('what no clipboard takes rejects, and the host hears that the field must keep its text', async t => {
  const large = 3 * 1024 * 1024;
  for (const [content, message] of [
    ['', 'E_INVALID_ARG copy: text and html are both empty'],
    [{ text: '', html: '' }, 'E_INVALID_ARG copy: text and html are both empty'],
    [{ text: 'a', html: 'h'.repeat(large) }, `E_QUOTA copy: html is ${large} bytes; the limit is 2097152`],
    ['é'.repeat(large / 2), `E_QUOTA copy: text is ${large} bytes; the limit is 2097152`],
  ]) {
    const { asked, settled, refused } = pressed(t, content);
    await turns();
    assert.deepEqual([asked, settled, refused()], [[], [message], 1]);
  }
});

test('copy reads text and html of an object that holds more, as the types let it pass', async t => {
  const { asked, refused } = pressed(t, { text: 'a', id: 7 });
  await turns();
  assert.deepEqual([asked, refused()], [[['a']], 0]);
});

test('copy is for handlers: during a render, or without a text, it throws, and the field must keep its text', t => {
  let refused = 0;
  globalThis.__lingxiaCopyRefused = () => { refused += 1; };
  t.after(() => { delete globalThis.__lingxiaCopyRefused; });
  assert.throws(() => describe(() => { copy('x'); return h('view', {}); }, {}), /copy/);
  for (const content of [42, null, ['a'], { html: '<b>a</b>' }]) {
    const page = () => h('button', { onClick: () => copy(content) }, 'Copy');
    assert.throws(() => dispatch(rendered(page).props.onClick), /VIEW_PROP: copy takes a string or \{ text, html \}/);
  }
  assert.equal(refused, 4);
});
