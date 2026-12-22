import { test } from 'node:test';
import assert from 'node:assert/strict';
import { configureActions, h, dispatch, takeActionRequests, receiveActionResponse, describe } from '../src/internal.js';
import { copy } from '../src/index.js';
import { rendered } from './support/wire.mjs';

test('copy asks Logic to write the clipboard and settles with its answer', async () => {
  configureActions({ __names: [], __modes: {} });
  let settled = 'pending';
  const page = () => h('button', { onClick: () => copy('npm run build').then(() => { settled = 'copied'; }, error => { settled = error.code; }) }, 'Copy');
  assert.equal(dispatch(rendered(page).props.onClick), true);
  const frame = JSON.parse(takeActionRequests()[0]);
  assert.deepEqual([frame.method, frame.params], ['clipboard.writeText', { text: 'npm run build' }]);
  receiveActionResponse({ v: 2, kind: 'res', id: frame.id, ok: true });
  for (let i = 0; i < 4; i++) await Promise.resolve();
  assert.equal(settled, 'copied');

  dispatch(rendered(page).props.onClick);
  const refused = JSON.parse(takeActionRequests()[0]);
  receiveActionResponse({ v: 2, kind: 'res', id: refused.id, ok: false, error: { code: 'E_PERMISSION_DENIED', message: 'refused' } });
  for (let i = 0; i < 4; i++) await Promise.resolve();
  assert.equal(settled, 'E_PERMISSION_DENIED', 'a refusal rejects as a failed action does');
});

test('copy is for handlers: during a render, or with anything but text, it throws', () => {
  assert.throws(() => describe(() => { copy('x'); return h('view', {}); }, {}), /copy/);
  configureActions({ __names: [], __modes: {} });
  const page = () => h('button', { onClick: () => copy(42) }, 'Copy');
  assert.throws(() => dispatch(rendered(page).props.onClick), /copy takes a string/);
});
