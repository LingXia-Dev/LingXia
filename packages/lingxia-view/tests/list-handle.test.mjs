import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, List, prepare, takeMovedAnchors, commit, discard, reset, useList, useLocal } from '../src/internal.js';
import { decode } from './support/wire.mjs';

const rows = count => Object.freeze(Array.from({ length: count }, (_, i) => `r${i}`));
const render = page => {
  const nodes = decode(prepare(page, { env: {} }));
  commit();
  return nodes.find(node => node.tag === 'list')?.props.listAnchor;
};

test('a List rests where its anchor prop or a scrollToIndex last put it', () => {
  reset();
  let anchor = { index: 2, align: 'start' }, items = rows(50), list;
  const page = () => { list = useList(); return h('view', {}, h(List, { ref: list, items, anchor, getKey: String, renderItem: item => h('text', {}, item) })); };
  assert.deepEqual(render(page), { index: 2, align: 'start' });
  list.scrollToIndex(40, { align: 'end' });
  const jump = render(page);
  assert.deepEqual({ ...jump, seq: 0 }, { index: 40, align: 'end', seq: 0 });
  assert.deepEqual(render(page), jump, 'an unchanged prop leaves the command in place');
  list.scrollToIndex(40, { align: 'end' });
  assert.ok(render(page).seq > jump.seq, 'the same row again is a new request');
  anchor = { index: 5, align: 'start' };
  assert.deepEqual(render(page), anchor, 'a changed prop wins after a command');
  list.scrollToIndex(10);
  anchor = { index: 7, align: 'end' };
  assert.equal(render(page).index, 10, 'the command wins a tie with a prop changed by the same handler');
  list.scrollToIndex(999, { durationMs: 300 });
  const glide = render(page);
  assert.deepEqual([glide.index, glide.align, glide.durationMs], [49, 'start', 300], 'past the end it goes to the last row');
  items = rows(30);
  assert.equal(render(page), undefined, 'a requested row the list lost leaves it where it is');
  list.scrollToIndex(3);
  render(page);
  items = rows(0);
  list.scrollToIndex(3);
  assert.equal(render(page), undefined, 'an empty list stays');
  list.scrollToIndex(3);
  anchor = 'end';
  assert.equal(render(page), 'end', 'a prop changed with a request an empty list cannot take still holds');
});

test('scrollToIndex on the last row with align end keeps the native hold at the end', () => {
  reset();
  let items = rows(20), list;
  const page = () => { list = useList(); return h(List, { ref: list, items, anchor: 'end', getKey: String, renderItem: item => h('text', {}, item) }); };
  assert.equal(render(page), 'end');
  list.scrollToIndex(0);
  render(page);
  list.scrollToIndex(items.length - 1, { align: 'end' });
  // A jump lets native pick the destination window first, as a changed prop does.
  assert.deepEqual(prepare(page, { env: {} }, {}, true), []);
  const [moved] = Object.values(JSON.parse(takeMovedAnchors()));
  discard();
  // Native holds a list at its end while its anchor is `"end"` or the last row with align end.
  const { seq, ...held } = JSON.parse(moved);
  assert.deepEqual(held, { index: 19, align: 'end' });
  assert.ok(Number.isSafeInteger(seq));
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
