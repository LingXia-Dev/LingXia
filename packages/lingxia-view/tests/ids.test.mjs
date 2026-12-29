import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { decode, rendered } from './support/wire.mjs';
import { h, listTag, describe, prepare, commit, reset, useLocal, useId, createView } from '../src/internal.js';

beforeEach(() => reset());

const all = { root: { start: 0, end: 3, leading: 0, trailing: 0 } };
const ids = buffer => decode(buffer).filter(node => node.props.elementId).map(node => node.props.elementId);

test('every element takes an id; a run does not, and ids hold no spaces', () => {
  for (const tag of ['view', 'text', 'image', 'scroll'])
    assert.equal(rendered(() => h('page', {}, h(tag, { id: `the-${tag}`, ...(tag === 'image' ? { src: 'a.png' } : {}) }))).children[0].props.elementId, `the-${tag}`);
  assert.equal(rendered(() => h('page', {}, h('input', { id: 'field', value: '' }))).children[0].props.elementId, 'field');
  assert.throws(() => describe(() => h('page', {}, h('text', {}, h('span', { id: 'run' }, 'x'))), {}), /VIEW_PROP: <span> is a run of its <text>; put id on the <text>/);
  assert.throws(() => describe(() => h('page', {}, h('view', { id: 'a b' })), {}), /VIEW_ID: an id is 1\.\.256 characters without spaces/);
});

test('an open popover carries its id as the element id', () => {
  const page = () => h('page', {}, h('popover', { id: 'menu', mode: 'manual', open: true, 'aria-label': 'Menu' }, h('text', {}, 'x')));
  assert.deepEqual(ids(describe(page, {})), ['menu']);
});

test('useId is stable across renders, distinct per instance, call site and list row', () => {
  function Field({ label }) { const a = useId(), b = useId(); return h('view', { id: a, 'aria-label': label }, h('text', { id: b }, label)); }
  let n;
  const page = () => { n = useLocal(0);
    return h('page', {}, h(Field, { key: 'one', label: `one ${n.value}` }), h(Field, { key: 'two', label: 'two' }),
      h(listTag, { count: 2, itemKeys: ['p', 'q'], row: () => h(Field, { label: 'row' }) })); };
  const first = ids(prepare(page, createView({}, {}), all)); commit();
  assert.equal(new Set(first).size, first.length, 'all distinct');
  assert.ok(first.every(id => /^lx-[0-9a-z]+$/.test(id)));
  n.set(1);
  assert.deepEqual(ids(prepare(page, createView({}, {}), all)), first);
  assert.throws(() => useId(), /VIEW_SCOPE/);
});

test('uncompiled code keys useId by call order', () => {
  function Pair() { return h('view', { id: useId() }, h('text', { id: useId() }, 'x')); }
  const [a, b] = ids(describe(() => h('page', {}, h(Pair)), {}));
  assert.ok(a && b && a !== b);
});

test('useId stays stable and distinct past the id cache, across renders that evict it', () => {
  // More ids than the cache keeps (4096), so a second render re-derives evicted ones.
  const rows = 1100;
  function Row() { return h('text', {}, [useId(), useId(), useId(), useId()].join(' ')); }
  const page = () => h('page', {}, Array.from({ length: rows }, (_, i) => h(Row, { key: `r${i}` })));
  const every = { root: { start: 0, end: 1, leading: 0, trailing: 0 } };
  const texts = buffer => decode(buffer).filter(node => node.tag === 'text').flatMap(node => node.text.split(' '));
  const first = texts(prepare(page, createView({}, {}), every)); commit();
  assert.equal(first.length, 4 * rows);
  assert.equal(new Set(first).size, 4 * rows, 'all distinct');
  assert.deepEqual(texts(prepare(page, createView({}, {}), every)), first);
});

test('glassId connects replacement geometry independently of element ids', () => {
  const control = expanded => () => h('page', {}, expanded
    ? h('view', { id: 'panel', glassId: 'player', style: { glass: 'prominent' } })
    : h('button', { id: 'play', glassId: 'player', onClick() {} }, 'Play'));
  const play = rendered(control(false)).children[0];
  const panel = rendered(control(true)).children[0];
  assert.deepEqual([play.props.elementId, panel.props.elementId], ['play', 'panel']);
  assert.equal(play.props.glassId, 'player');
  assert.equal(panel.props.glassId, 'player');
  assert.equal(panel.props.glass, 'prominent');
  assert.equal(panel.props.onClick, undefined);
});

test('glassId catches invalid link names at the element boundary', () => {
  for (const glassId of ['', 'bad name', 'x'.repeat(257), 5]) {
    assert.throws(() => describe(() => h('page', {}, h('view', { glassId })), {}), /VIEW_ID: glassId/);
  }
});

test('glassTint accepts a theme color on its own or alongside a glassId', () => {
  const panel = rendered(() => h('page', {}, h('view', { style: { glassTint: 'accent' } }),
    h('button', { glassId: 'player', style: { glassTint: '#ff000080' } }, 'Play')));
  assert.deepEqual(panel.children.map(node => node.props.glassTint), ['accent', '#ff000080']);
});

test('glassId is held to the bytes the host counts, and glassMerge has a range', () => {
  const draw = node => () => describe(() => h('page', {}, node()), {});
  assert.doesNotThrow(draw(() => h('view', { glassId: '甲'.repeat(85), style: { glass: 'regular' } })));
  assert.throws(draw(() => h('view', { glassId: '甲'.repeat(86), style: { glass: 'regular' } })), /glassId is 1\.\.256 UTF-8 bytes/);
  assert.doesNotThrow(draw(() => h('view', { style: { glass: 'none', backgroundColor: 'transparent', glassMerge: 32 } })));
  assert.throws(draw(() => h('view', { style: { glassMerge: 40 } })), /glassMerge takes a number from 0 to 32; got 40/);
});

test('an element that paints over the glass it would join leaves its children apart, and says so once', () => {
  const said = [];
  globalThis.__lingxiaWarn = message => said.push(message);
  try {
    const box = style => rendered(() => h('page', {}, h('view', { style: { glassMerge: 4, ...style } }))).children[0].props;
    assert.equal(box({}).glassMerge, 4);
    assert.deepEqual(said, []);
    assert.equal(box({ backgroundColor: 'surface' }).glassMerge, undefined);
    assert.match(said.join(), /a background would cover it.*stay apart/);
    assert.equal(box({ glass: 'regular' }).glassMerge, undefined);
  } finally { delete globalThis.__lingxiaWarn; }
});
