import { test } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import { h, prepare, commit, reset, dispatch, useLocal, useRef, useEvery, runTimers, timerDue } from '../src/internal.js';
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

// A save as a dev session applies it: the new module's functions render against the same runtime.
const swap = next => { globalThis.__lingxiaHotSwap.begin(); try { const out = render(next); globalThis.__lingxiaHotSwap.settle(); return out; } catch (error) { globalThis.__lingxiaHotSwap.rollback(); throw error; } };
const stamped = (fn, id, sig) => Object.assign(fn, { __lxid: id, __lxsig: sig });

test('a hot swap keeps what refs and locals hold by reference', () => {
  reset();
  enableHotSwap();
  class Cache { constructor() { this.hits = 0; } }
  const seen = [];
  const version = label => stamped(() => {
    const count = useLocal(0), map = useRef(new Map()), instance = useRef(new Cache()), fn = useRef(null);
    seen.push({ count, map: map.current, instance: instance.current, fn });
    return h('page', {}, h('button', { 'data-testid': 't', onClick: () => count.set(3) }, `${label} ${count.value}`));
  }, 'pages/a#render', 'useLocal{count}(0) useRef{map} useRef{instance} useRef{fn}');
  const before = render(version('before'));
  const first = seen.at(-1);
  first.map.set('k', 1);
  first.instance.hits = 5;
  first.fn.current = () => 'kept';
  dispatch(byId(before, 't').props.onClick);
  const nodes = swap(version('after'));
  const after = seen.at(-1);
  assert.equal(byId(nodes, 't').text, 'after 3', 'useLocal keeps its value');
  assert.equal(after.map, first.map, 'the same Map');
  assert.equal(after.instance, first.instance, 'the same instance');
  assert.equal(after.instance.hits, 5);
  assert.equal(after.fn.current(), 'kept', 'the same function');
});

test('a hot swap remounts a component whose hook signature changed, with what it renders', () => {
  reset();
  enableHotSwap();
  const Child = stamped(() => { const n = useLocal(0); return h('button', { 'data-testid': 'child', onClick: () => n.set(n.value + 1) }, `child ${n.value}`); }, 'a#Child', 'useLocal{n}(0)');
  const card = sig => stamped(() => { const n = useLocal(0); useRef(null); return h('view', {}, h('button', { 'data-testid': 'card', onClick: () => n.set(n.value + 1) }, `card ${n.value}`), h(Child, {})); }, 'a#Card', sig);
  const other = stamped(() => { const n = useLocal(0); return h('button', { 'data-testid': 'other', onClick: () => n.set(n.value + 1) }, `other ${n.value}`); }, 'a#Other', 'useLocal{n}(0)');
  const page = Card => () => h('page', {}, h(Card, {}), h(other, {}));
  let nodes = render(page(card('useLocal{n}(0) useRef')));
  for (const id of ['card', 'child', 'other']) dispatch(byId(nodes, id).props.onClick);
  nodes = render(page(card('useLocal{n}(0) useRef')));
  assert.deepEqual(['card', 'child', 'other'].map(id => byId(nodes, id).text), ['card 1', 'child 1', 'other 1']);
  nodes = swap(page(card('useLocal{n}(0) useRef')));
  assert.deepEqual(['card', 'child', 'other'].map(id => byId(nodes, id).text), ['card 1', 'child 1', 'other 1'], 'same signatures keep state');
  nodes = swap(page(card('useRef useLocal{n}(0)')));
  assert.deepEqual(['card', 'child', 'other'].map(id => byId(nodes, id).text), ['card 0', 'child 0', 'other 1'], 'a changed one remounts its subtree only');
  nodes = render(page(card('useRef useLocal{n}(0)')));
  dispatch(byId(nodes, 'card').props.onClick);
  nodes = swap(page(card('useRef useLocal{n}(0)')));
  assert.equal(byId(nodes, 'card').text, 'card 1', 'and its new state carries the next swap');
});

test('a hot swap whose render throws puts the old module back', () => {
  reset();
  enableHotSwap();
  const view = label => stamped(() => { const n = useLocal(0); return h('page', {}, h('button', { 'data-testid': 'b', onClick: () => n.set(n.value + 1) }, `${label} ${n.value}`)); }, 'a#render', 'useLocal{n}(0)');
  const nodes = render(view('ok'));
  dispatch(byId(nodes, 'b').props.onClick);
  const before = Object.getOwnPropertyNames(globalThis).length;
  globalThis.__lingxiaHotSwap.begin();
  globalThis.__fromNewModule = 1;
  assert.throws(() => render(() => { useLocal(0); throw Error('typo'); }), /typo/);
  globalThis.__lingxiaHotSwap.rollback();
  assert.equal('__fromNewModule' in globalThis, false, 'what the new module set is gone');
  assert.equal(Object.getOwnPropertyNames(globalThis).length, before);
  assert.equal(byId(render(view('ok')), 'b').text, 'ok 1', 'the pending update survives the rollback');
});
test('a hot swap keeps a repetition running on the new code, and a remount stops the old one once', () => {
  reset();
  enableHotSwap();
  const log = [];
  const ticker = (label, sig) => stamped(() => { useEvery(1000, () => log.push(label)); return h('view', {}); }, 'a#Ticker', sig);
  const page = Ticker => () => h('page', {}, h(Ticker, {}));
  render(page(ticker('v1', 'useEvery')));
  runTimers(1000);
  swap(page(ticker('v2', 'useEvery')));
  runTimers(2000);
  assert.deepEqual(log, ['v1', 'v2'], 'one repetition, now calling the saved code');
  swap(page(ticker('v3', 'useEvery useLocal{n}(0)')));
  assert.equal(timerDue(), 3000, 'the remounted one starts its own wait');
  runTimers(2999);
  runTimers(3000);
  assert.deepEqual(log, ['v1', 'v2', 'v3'], 'the old repetition never fires again');
});
