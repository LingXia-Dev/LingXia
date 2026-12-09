import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, List, prepare, prepareWindows, commit, discard, dispatch, reset } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('onReorder on a view or a scroll hears the drop as { fromIndex, toIndex, timeStamp }', () => {
  reset();
  const seen = [];
  const nodes = render(() => h('page', {},
    h('view', { onReorder: event => seen.push(event), 'data-testid': 'list' },
      ['a', 'b', 'c'].map(key => h('view', { key },
        h('text', {}, key),
        h('view', { reorderHandle: true, 'aria-label': `Reorder ${key}`, 'data-testid': `grip-${key}` })))),
    h('scroll', { onReorder: event => seen.push(event), 'data-testid': 'scroll' }, h('view', { key: 'x' }))));
  dispatch(byId(nodes, 'list').props.onReorder, JSON.stringify({ fromIndex: 0, toIndex: 2 }), 7);
  dispatch(byId(nodes, 'scroll').props.onReorder, JSON.stringify({ fromIndex: 1, toIndex: 0 }), 8);
  assert.deepEqual(seen, [{ fromIndex: 0, toIndex: 2, timeStamp: 7 }, { fromIndex: 1, toIndex: 0, timeStamp: 8 }]);
  assert.ok(Object.isFrozen(seen[0]));
  assert.equal(byId(nodes, 'grip-a').props.reorderHandle, 1);
});

test('onReorder and reorderHandle refuse what they cannot mean', () => {
  reset();
  assert.throws(() => render(() => h('page', {}, h('view', { onReorder: 'move' }))), /onReorder takes a function/);
  assert.throws(() => render(() => h('page', {}, h('text', { onReorder() {} }, 'x'))), /onReorder/);
  assert.throws(() => render(() => h('page', {}, h('view', { onReorder() {}, drag: 'x', 'aria-label': 'Row' }))), /onReorder moves the children/);
  assert.throws(() => render(() => h('page', {}, h('view', { reorderHandle: true }))), /reorderHandle needs aria-label/);
  assert.throws(() => render(() => h('page', {}, h('button', { reorderHandle: true, 'aria-label': 'Grip', onClick() {} }))), /reorderHandle/);
});

test('a List hears its drop by item index, and builds a lifted row apart from its window', () => {
  reset();
  const seen = [];
  const items = Object.freeze(Array.from({ length: 40 }, (_, i) => `k${i}`));
  const page = () => h('page', {}, h(List, { 'data-testid': 'list', items, getKey: key => key, onReorder: event => seen.push(event),
    renderItem: key => h('view', { 'data-testid': key }, h('text', {}, key)) }));
  const rows = nodes => nodes.filter(node => node.props.listRowIndex !== undefined).map(node => node.props.listRowIndex);
  const at = (start, end, extra = {}) => ({ start, end, leading: start * 40, trailing: (40 - end) * 40, ...extra });
  let nodes = render(() => page());
  const list = () => nodes.find(node => node.tag === 'list');
  dispatch(list().props.onReorder, JSON.stringify({ fromIndex: 2, toIndex: 30 }), 9);
  assert.deepEqual(seen, [{ fromIndex: 2, toIndex: 30, timeStamp: 9 }]);
  // The row stays built before the window, the rows between it and the window as one extent.
  nodes = decode(prepare(page, { env: {} }, { [list().props.listId]: at(20, 24, { leading: 80, pinned: 2, pinnedSpacer: 680 }) })); commit();
  assert.deepEqual(rows(nodes), [2, 20, 21, 22, 23]);
  assert.equal(list().props.listPinnedSpacer, 680);
  nodes = decode(prepareWindows({ [list().props.listId]: at(0, 4, { trailing: 40 * 29, pinned: 33, pinnedSpacer: 29 * 40 }) })); commit();
  assert.deepEqual(rows(nodes), [0, 1, 2, 3, 33], 'after the window it comes last');
  nodes = decode(prepareWindows({ [list().props.listId]: at(0, 4) })); commit();
  assert.deepEqual(rows(nodes), [0, 1, 2, 3]);
  assert.equal(list().props.listPinnedSpacer, undefined, 'dropped, the window is whole again');
  assert.throws(() => prepareWindows({ [list().props.listId]: at(0, 4, { pinned: 2, pinnedSpacer: 0 }) }), /VIEW_LIST: invalid window/);
  discard();
});

test('reorderFixed marks a child that never moves, and refuses a grip of its own', () => {
  reset();
  const nodes = render(() => h('page', {}, h('view', { onReorder() {} },
    h('view', { key: 'a' }), h('view', { key: 'end', reorderFixed: true, 'data-testid': 'end' }))));
  assert.equal(byId(nodes, 'end').props.reorderFixed, 1);
  assert.throws(() => render(() => h('page', {}, h('view', { reorderFixed: 'yes' }))), /reorderFixed is a boolean/);
  assert.throws(() => render(() => h('page', {}, h('view', { reorderFixed: true, reorderHandle: true, 'aria-label': 'Grip' }))), /reorderFixed child does not move/);
});
