import { test } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import { h, prepare, commit, reset, dispatch, useLocal, useRef } from '../src/internal.js';
import { hasLocalUpdates } from '../src/runtime/hooks.js';
import { enableHotSwap } from '../src/runtime/hot-swap.js';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('useRef keeps one box per component instance across renders, and setting it never renders', () => {
  reset();
  const seen = [];
  const Counter = ({ id }) => {
    const taps = useRef(0), label = useRef('first');
    seen.push([id, taps, label.current]);
    return h('button', { 'data-testid': id, onClick: () => { taps.current++; } }, id);
  };
  let n = 0;
  const view = () => { useLocal(0); return h('page', {}, h('text', {}, `n ${n}`), h(Counter, { id: 'a', n, key: 'a' }), h(Counter, { id: 'b', n, key: 'b' })); };
  const nodes = render(view);
  dispatch(byId(nodes, 'a').props.onClick);
  dispatch(byId(nodes, 'a').props.onClick);
  assert.equal(hasLocalUpdates(), false, 'a ref set renders nothing');
  n++; render(view);
  assert.equal(seen.length, 4, 'each instance ran twice');
  const [[, a1], [, b1], [, a2], [, b2]] = seen;
  assert.equal(a1, a2, 'the same box across renders');
  assert.notEqual(a1, b1, 'one box per instance');
  assert.equal(a2.current, 2);
  assert.equal(b2.current, 0);
  assert.throws(() => useRef(0), /VIEW_SCOPE: useRef outside render/);
});

test('a ref holding data carries over a hot swap; one holding anything else starts again', () => {
  reset();
  enableHotSwap();
  let data, fn;
  const view = () => { data = useRef({ count: 0 }); fn = useRef(null); return h('page', {}); };
  render(view);
  data.current = { count: 3 };
  fn.current = () => 1;
  const state = globalThis.__lingxiaExportState();
  reset();
  globalThis.__lingxiaImportState(state);
  render(view);
  assert.deepEqual(data.current, { count: 3 });
  data.current.count++;
  assert.equal(data.current.count, 4, 'the carried value is the ref\'s own, not frozen');
  assert.equal(fn.current, null);
});
