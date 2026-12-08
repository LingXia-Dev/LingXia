import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, haptic, reset, useLocal } from '../src/internal.js';
import { takeHaptic } from '../src/runtime/haptic.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };

test('haptic() rides the frame its handler causes, or plays at once from a handler that changes nothing', () => {
  reset();
  const view = () => {
    const n = useLocal(0);
    return h('page', {},
      h('button', { 'data-testid': 'step', onClick: () => { haptic(); n.set(n.value + 1); } }, String(n.value)),
      h('button', { 'data-testid': 'idle', onClick: () => haptic() }, 'idle'));
  };
  const nodes = render(view);
  const handle = id => nodes.find(node => node.testId === id).props.onClick;
  dispatch(handle('idle'), undefined, 1);
  assert.equal(takeHaptic(), true, 'no frame to carry it: the host takes it after the handler');
  dispatch(handle('step'), undefined, 2);
  render(view);
  assert.equal(takeHaptic(), true);
  assert.equal(takeHaptic(), false, 'once');
  assert.throws(() => render(() => { haptic(); return h('page', {}); }), /haptic/);
});

test('haptic() after an await or from a throwing handler plays nothing later', async (t) => {
  reset();
  const warnings = [];
  t.mock.method(console, 'warn', message => warnings.push(message));
  let n;
  const view = () => {
    n = useLocal(0);
    return h('page', {},
      h('button', { 'data-testid': 'late', onClick: async () => { await null; haptic(); } }, 'late'),
      h('button', { 'data-testid': 'boom', onClick: () => { haptic(); n.set(1); throw Error('boom'); } }, 'boom'));
  };
  const nodes = render(view);
  const handle = id => nodes.find(node => node.testId === id).props.onClick;
  dispatch(handle('late'), undefined, 1);
  await null; await null;
  n.set(2);
  render(view);
  assert.equal(takeHaptic(), false, 'after an await');
  assert.equal(warnings.length, 1, 'a dev build says why, once');
  assert.match(warnings[0], /VIEW_HAPTIC: haptic\(\) played nothing.*lx\.device\.haptics/);
  try { dispatch(handle('boom'), undefined, 2); } catch {}
  assert.equal(takeHaptic(), false, 'the throw discarded its turn');
});
