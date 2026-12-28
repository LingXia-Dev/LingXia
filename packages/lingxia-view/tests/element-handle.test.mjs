import { test, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { decode } from './support/wire.mjs';
import { h, List, listTag, prepare, prepareWindows, commit, discard, reset, dispatch, useLocal, useElement, useCanvas } from '../src/internal.js';
import { takeReveals } from '../src/runtime/reveal.js';

beforeEach(() => reset());

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('useElement focuses and reveals the element ref attaches it to, and reads its box without rendering', () => {
  let field, card;
  const view = () => {
    field = useElement(); card = useElement();
    const draft = useLocal('');
    return h('page', {}, h('input', { ref: field, bind: draft, 'aria-label': 'Name', 'data-testid': 'name' }),
      h('view', { ref: card, id: 'card', 'data-testid': 'card' }));
  };
  render(view);
  const first = field;
  let nodes = render(view);
  assert.equal(field, first, 'one handle across renders');
  assert.match(byId(nodes, 'name').props.elementId, /^lx-/, 'an element without an id takes the handle\'s');
  assert.equal(byId(nodes, 'card').props.elementId, 'card', 'the author\'s id stays');
  assert.equal(card.box, null);
  dispatch(byId(nodes, 'card').props.onLayout, JSON.stringify({ width: 120, height: 40, minContentWidth: 10, maxContentWidth: 90 }));
  assert.deepEqual(card.box, { width: 120, height: 40, minContentWidth: 10, maxContentWidth: 90, truncated: false });
  field.focus();
  nodes = render(view);
  assert.equal(byId(nodes, 'name').props.focusRequest, 1);
  card.reveal({ block: 'start' });
  field.reveal();
  assert.equal(takeReveals(), JSON.stringify([{ id: 'card', block: 'start' }, byId(nodes, 'name').props.elementId]));
  assert.throws(() => prepare(() => { useElement().focus(); return h('page', {}); }, { env: {} }), /VIEW_RENDER: focus during render/);
});

test('a handle whose element left does nothing and says so once in dev', () => {
  const warnings = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  try {
    let handle, shown = true;
    const view = () => { handle = useElement(); return h('page', {}, shown ? h('view', { ref: handle }) : null); };
    render(view);
    shown = false; render(view);
    // A focus waits for the render it causes, in case that brings the element back; then it lapses.
    handle.focus(); render(view); handle.reveal();
    assert.equal(takeReveals(), '[]');
    assert.equal(warnings.length, 1);
    assert.match(warnings[0], /VIEW_REF: focus\(\) on the useElement handle .* did nothing: its element is not on the page/);
  } finally { delete globalThis.__lingxiaWarn; }
});

test('a keyed row detaches its element outside the window and loses its handle only when its key leaves', () => {
  let items = ['a', 'b', 'c'];
  const handles = new Map();
  const view = () => h(List, { items, getKey: String, renderItem: key => {
    const ref = useElement();
    handles.set(key, ref);
    return h('view', {}, h('view', { ref, id: key, 'data-testid': key }));
  } });
  const first = render(view), a = handles.get('a');
  const id = first.find(node => node.tag === 'list').props.listId;
  const at = start => ({ [id]: { start, end: start + 1, leading: start * 40, trailing: (items.length - start - 1) * 40 } });
  const layout = byId(first, 'a').props.onLayout;
  prepareWindows(at(1)); discard();
  a.reveal();
  assert.equal(takeReveals(), '["a"]');
  prepareWindows(at(1)); commit();
  a.reveal();
  assert.equal(takeReveals(), '[]');
  assert.equal(dispatch(layout, '{"width":80,"height":40}'), false);
  assert.equal(a.box, null);
  const back = decode(prepareWindows(at(0))); commit();
  assert.equal(handles.get('a'), a);
  assert.equal(dispatch(byId(back, 'a').props.onLayout, '{"width":90,"height":40}'), true);
  assert.equal(a.box.width, 90);
  a.reveal();
  assert.equal(takeReveals(), '["a"]');

  prepareWindows(at(1)); commit();
  items = ['c', 'b']; render(view);
  items = ['a', 'b', 'c']; render(view);
  prepareWindows(at(0)); commit();
  assert.notEqual(handles.get('a'), a);
  a.reveal();
  assert.equal(takeReveals(), '[]');
  handles.get('a').reveal();
  assert.equal(takeReveals(), '["a"]');
});

test('only a committed window can transfer a page handle, and a pinned row still owns it', () => {
  let handle;
  render(() => {
    handle = useElement();
    return h(listTag, { count: 2, row: i => h('view', { id: `row-${i}`, ref: handle }) });
  });
  const next = { start: 1, end: 2, leading: 40, trailing: 0 };
  assert.throws(() => prepareWindows({ root: { ...next, leading: 0, pinned: [0], gaps: [0] } }), /VIEW_REF/);
  prepareWindows({ root: next }); discard();
  handle.reveal();
  assert.equal(takeReveals(), '["row-0"]');
  prepareWindows({ root: next }); commit();
  handle.reveal();
  assert.equal(takeReveals(), '["row-1"]');
});

test('a page handle drops focus with its virtual row, including a memoized child', () => {
  let handle;
  function Field() { return h('button', { ref: handle, id: 'field', 'data-testid': 'field', onClick() {} }, 'Edit'); }
  const view = () => {
    handle = useElement();
    return h(listTag, { count: 100, row: i => i === 0 ? h(Field, {}) : h('text', {}, String(i)) });
  };
  const at = start => ({ root: { start, end: start + 1, leading: start * 40, trailing: (99 - start) * 40 } });
  render(view);
  handle.focus();
  const focused = byId(render(view), 'field').props;
  assert.equal(focused.focusRequest, 1);
  handle.focus();
  prepareWindows(at(50)); commit();
  handle.reveal();
  assert.equal(takeReveals(), '[]');
  const back = byId(decode(prepareWindows(at(0))), 'field').props; commit();
  assert.equal(back.focusRequest, undefined);
  assert.notEqual(back.onLayout, focused.onLayout);
  handle.reveal();
  assert.equal(takeReveals(), '["field"]');
  handle.focus();
  assert.ok(byId(render(view), 'field').props.focusRequest > focused.focusRequest);
});

test('ref takes a handle of its element\'s kind, on one element', () => {
  assert.throws(() => render(() => h('page', {}, h('view', { ref: useCanvas() }))), /VIEW_REF: a useCanvas handle attaches to a <canvas>; a <view> takes useElement\(\)/);
  assert.throws(() => render(() => h('page', {}, h('canvas', { ref: useElement(), 'aria-label': 'A' }))), /VIEW_CANVAS: ref takes the handle useCanvas\(\) returns/);
  assert.throws(() => render(() => h('page', {}, h('view', { ref: {} }))), /VIEW_REF: ref on <view> takes the handle useElement\(\) returns/);
  assert.throws(() => render(() => { const one = useElement(); return h('page', {}, h('view', { ref: one }), h('text', { ref: one }, 'x')); }), /VIEW_REF: a useElement handle attaches to one element/);
});

test('a canvas handle reaches its element too', () => {
  let pad;
  const nodes = render(() => { pad = useCanvas(); return h('page', {}, h('canvas', { ref: pad, tabIndex: -1, 'aria-label': 'Pad', 'data-testid': 'pad' })); });
  dispatch(byId(nodes, 'pad').props.onLayout, JSON.stringify({ width: 50, height: 20, minContentWidth: 0, maxContentWidth: 0 }));
  assert.equal(pad.box.width, 50);
  pad.reveal();
  assert.equal(takeReveals(), JSON.stringify([byId(nodes, 'pad').props.elementId]));
});

test('focus() from the handler that brings its element on focuses it as it arrives; one that never comes lapses', () => {
  let handle, open;
  const view = () => {
    handle = useElement(); open = useLocal(false);
    return h('page', {}, open.value ? h('button', { ref: handle, 'data-testid': 'first', onClick() {} }, 'First') : null);
  };
  render(view);
  open.set(true); handle.focus();
  assert.equal(byId(render(view), 'first').props.focusRequest, 1);
  open.set(false); render(view);
  handle.focus(); render(view);
  open.set(true);
  assert.equal(byId(render(view), 'first').props.focusRequest, undefined, 'neither the lapsed request nor the one it took before is carried to a later mount');
  open.set(false); render(view);
  open.set(true); handle.focus();
  assert.equal(byId(render(view), 'first').props.focusRequest, 2, 'a new one is');
});

test('a canvas takes the handle of the kind it mounted as: useCanvas for 2D, useElement for WebGPU', () => {
  const gpu = (ref, key) => h('canvas', { key, ref, context: 'webgpu', 'aria-label': 'Game', 'data-testid': 'game', onContext() {} });
  assert.throws(() => render(() => h('page', {}, gpu(useCanvas()))),
    /VIEW_CANVAS: a context="webgpu" canvas takes useElement\(\) as its ref; useCanvas\(\) draws a 2D canvas/);
  reset();
  assert.throws(() => render(() => h('page', {}, h('canvas', { ref: useElement(), 'aria-label': 'A' }))),
    /VIEW_CANVAS: ref takes the handle useCanvas\(\) returns; useElement\(\) fits a context="webgpu" canvas/);
  reset();

  let game;
  const nodes = render(() => { game = useElement(); return h('page', {}, gpu(game)); });
  dispatch(byId(nodes, 'game').props.onLayout, JSON.stringify({ width: 80, height: 60, minContentWidth: 0, maxContentWidth: 0, scale: 2 }));
  assert.equal(game.box.width, 80, 'a WebGPU canvas reports its box through useElement');
  assert.equal(game.draw, undefined, 'and has no 2D drawing');
  reset();

  // The kind is read at mount: a new key remounts the canvas as the other kind, with that kind's handle.
  let mode = 'webgpu', pad, element;
  const view = () => {
    pad = useCanvas(); element = useElement();
    return h('page', {}, mode === 'webgpu' ? gpu(element, 'g') : h('canvas', { key: '2d', ref: pad, 'aria-label': 'Pad', 'data-testid': 'pad' }));
  };
  render(view);
  mode = '2d';
  const remounted = render(view);
  assert.ok(byId(remounted, 'pad'), 'the 2D canvas mounted under its key');
  mode = 'webgpu';
  assert.ok(byId(render(view), 'game'), 'and back');
});
