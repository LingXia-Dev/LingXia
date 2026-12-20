import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, List, prepare, prepareWindows, takeMovedAnchors, commit, discard, reset, useList, useLocal } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const rows = count => Object.freeze(Array.from({ length: count }, (_, i) => `r${i}`));
const wire = page => {
  const nodes = decode(prepare(page, { env: {} }));
  commit();
  const props = nodes.find(node => node.tag === 'list')?.props;
  return { anchor: props?.listAnchor, request: props?.listScroll };
};
const render = page => wire(page).request;

test('a request moves the List once, beside its anchor prop, which stays where it rests', () => {
  reset();
  let anchor = 'end', items = rows(50), list;
  const page = () => { list = useList(); return h('view', {}, h(List, { ref: list, items, anchor, getKey: String, renderItem: item => h('text', {}, item) })); };
  assert.deepEqual(wire(page), { anchor: 'end', request: undefined });
  list.scrollToIndex(40, { align: 'end' });
  const jump = wire(page);
  assert.equal(jump.anchor, 'end', 'the prop is still on the wire');
  assert.deepEqual({ ...jump.request, seq: 0 }, { index: 40, align: 'end', seq: 0 });
  const windowPass = decode(prepareWindows({})).find(node => node.tag === 'list').props;
  commit();
  assert.deepEqual([windowPass.listAnchor, windowPass.listScroll], ['end', undefined], 'a window pass over the committed page does not send it again');
  assert.deepEqual(wire(page), { anchor: 'end', request: undefined }, 'the request is sent once');
  list.scrollToIndex(40, { align: 'end' });
  assert.ok(render(page).seq > jump.request.seq, 'the same row again is a new request');
  list.scrollToIndex(999, { durationMs: 300 });
  const glide = render(page);
  assert.deepEqual([glide.index, glide.align, glide.durationMs], [49, 'start', 300], 'past the end it goes to the last row');
  items = rows(0);
  list.scrollToIndex(3);
  assert.deepEqual(wire(page), { anchor: 'end', request: undefined }, 'an empty list stays');
  items = rows(5);
  assert.equal(render(page), undefined, 'and does not take it later');
});

test('a request wins a tie with a prop changed by the same handler; a later prop moves it again', () => {
  reset();
  let anchor = { index: 2, align: 'start' }, list;
  const page = () => { list = useList(); return h(List, { ref: list, items: rows(50), anchor, getKey: String, renderItem: item => h('text', {}, item) }); };
  render(page);
  list.scrollToIndex(10);
  anchor = { index: 7, align: 'end' };
  assert.equal(prepare(page, { env: {} }, {}, true).length, 0);
  assert.equal(JSON.parse(Object.values(JSON.parse(takeMovedAnchors()))[0]).index, 10, 'native moves to the request');
  prepareWindows({});
  commit();
  anchor = { index: 5, align: 'start' };
  assert.equal(prepare(page, { env: {} }, {}, true).length, 0);
  assert.deepEqual(JSON.parse(Object.values(JSON.parse(takeMovedAnchors()))[0]), anchor, 'a changed prop moves it');
  discard();
});

test('scrollToEnd counts the rows of the render the handler causes; an empty list stays', () => {
  reset();
  let items = rows(20), list;
  const page = () => { list = useList(); return h(List, { ref: list, items, anchor: 'end', getKey: String, renderItem: item => h('text', {}, item) }); };
  render(page);
  list.scrollToIndex(0);
  render(page);
  list.scrollToEnd();
  items = rows(25);
  const { seq, ...end } = render(page);
  assert.deepEqual(end, { end: true });
  assert.ok(Number.isSafeInteger(seq));
  list.scrollToEnd({ durationMs: 250 });
  assert.equal(render(page).durationMs, 250);
  items = rows(0);
  list.scrollToEnd();
  assert.equal(render(page), undefined);
  for (const options of [{ align: 'end' }, { durationMs: -1 }, null, 'smooth'])
    assert.throws(() => list.scrollToEnd(options), /VIEW_PROP: scrollToEnd options/);
  assert.throws(() => render(() => { const own = useList(); own.scrollToEnd(); return h('view'); }), /scrollToEnd/);
});

test('scrollToIndex checks its index and options, and runs only in a handler', () => {
  reset();
  let list;
  const page = () => { list = useList(); return h(List, { ref: list, items: rows(3), getKey: String, renderItem: item => h('text', {}, item) }); };
  render(page);
  for (const index of [1.5, -1, NaN, '2']) assert.throws(() => list.scrollToIndex(index), /VIEW_PROP: scrollToIndex takes a row index/);
  for (const options of [{ align: 'center' }, { durationMs: -1 }, { durationMs: 60001 }, { behavior: 'smooth' }, null, 'end'])
    assert.throws(() => list.scrollToIndex(0, options), /VIEW_PROP: scrollToIndex options/);
  assert.throws(() => render(() => { const own = useList(); own.scrollToIndex(0); return h('view'); }), /scrollToIndex/);
});

test('a List anchor is "end" or { index, align }', () => {
  reset();
  for (const anchor of [{ index: 1, align: 'start', seq: 1 }, { index: 1, align: 'start', durationMs: 100 }])
    assert.throws(() => prepare(() => h(List, { items: rows(3), anchor, getKey: String, renderItem: item => h('text', {}, item) }), { env: {} }),
      /VIEW_LIST: anchor is "end" or \{ index, align \}/);
});

test('a List the handler brings on takes its scrollToIndex; one that never comes says so once', () => {
  reset();
  let list, open, mounts = true;
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  try {
    const page = () => {
      list = useList(); open = useLocal(false);
      return h('view', {}, open.value && mounts ? h(List, { ref: list, items: rows(30), getKey: String, renderItem: item => h('text', {}, item) }) : null);
    };
    render(page);
    open.set(true);
    list.scrollToIndex(12);
    assert.equal(render(page).index, 12);
    open.set(false);
    render(page);
    open.set(true);
    assert.equal(render(page), undefined, 'a remounted List does not take the request an earlier one took');
    open.set(false);
    render(page);
    mounts = false;
    list.scrollToIndex(4);
    list.scrollToIndex(5);
    render(page);
    assert.deepEqual(warnings, ['VIEW_REF: scrollToIndex() on the useList handle "~0" did nothing: its <List> is not on the page']);
  } finally { delete globalThis.__lingxiaWarn; }
});

test('a useList handle attaches to a <List> only', () => {
  reset();
  assert.throws(() => prepare(() => h('view', { ref: useList() }), { env: {} }), /VIEW_REF: a useList handle attaches to a <List>; a <view> takes useElement\(\)/);
});
