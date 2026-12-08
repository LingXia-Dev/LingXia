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

test('a ref holding data carries over a hot swap; one holding anything else starts again and says why', () => {
  reset();
  enableHotSwap();
  class Cache { constructor() { this.hits = 0; } }
  const refs = {};
  const view = () => {
    refs.data = useRef({ count: 0 }); refs.fn = useRef(null); refs.map = useRef(new Map());
    refs.instance = useRef(new Cache()); refs.nested = useRef({ list: [1] });
    return h('page', {});
  };
  render(view);
  refs.data.current = { count: 3, tags: ['a'], none: null };
  refs.fn.current = () => 1;
  refs.map.current.set('a', 1);
  refs.instance.current.hits = 5;
  refs.nested.current = { list: [1, undefined] };
  const warned = [], warn = console.warn;
  console.warn = message => warned.push(message);
  let state;
  try { state = globalThis.__lingxiaExportState(); } finally { console.warn = warn; }
  reset();
  globalThis.__lingxiaImportState(state);
  render(view);
  assert.deepEqual(refs.data.current, { count: 3, tags: ['a'], none: null });
  refs.data.current.count++;
  assert.equal(refs.data.current.count, 4, 'the carried value is the ref\'s own, not frozen');
  // Through JSON a Map would arrive as {} and a class instance as a plain object.
  assert.equal(refs.fn.current, null);
  assert.ok(refs.map.current instanceof Map && refs.map.current.size === 0);
  assert.ok(refs.instance.current instanceof Cache && refs.instance.current.hits === 0);
  assert.deepEqual(refs.nested.current, { list: [1] });
  assert.equal(warned.length, 4, warned.join('\n'));
  for (const [i, what] of ['a function at current', 'a Map at current', 'a Cache at current', 'undefined at current.list[1]'].entries())
    assert.match(warned[i], new RegExp(`^VIEW_SWAP: useRef in .+ holds ${what.replace(/[[\]]/g, '\\$&')}; it starts again from its initial value$`));
});
