import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { h, prepare, commit, dispatch, useBox, reset } from '../src/internal.js';
import { hasLocalUpdates } from '../src/runtime/hooks.js';
import { render as renderPage, textOf } from '@lingxia/view/testing';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);
const size = (width, height) => JSON.stringify({ width, height });

test('useBox is null until the element is laid out, then holds its size and re-renders on a change', () => {
  reset();
  const view = () => {
    const box = useBox();
    return h('page', {}, h('view', { box, 'data-testid': 'chart' }),
      h('text', { 'data-testid': 'out' }, box.value ? `${box.value.width}x${box.value.height}` : 'none'));
  };
  let nodes = render(view);
  assert.equal(byId(nodes, 'out').text, 'none');
  assert.equal(dispatch(byId(nodes, 'chart').props.onLayout, size(320, 180.125)), true);
  assert.equal(hasLocalUpdates(), true);
  nodes = render(view);
  assert.equal(byId(nodes, 'out').text, '320x180.125');
  dispatch(byId(nodes, 'chart').props.onLayout, size(320, 180.125));
  assert.equal(hasLocalUpdates(), false, 'the same size renders nothing again');
  dispatch(byId(nodes, 'chart').props.onLayout, size(200, 180.125));
  assert.equal(byId(render(view), 'out').text, '200x180.125');
});

test('a box says whether its text is cut: false when the report leaves it out, and a flip alone re-renders', () => {
  reset();
  const view = () => {
    const box = useBox();
    return h('page', {}, h('text', { box, 'data-testid': 'label' }, 'A label'),
      h('text', { 'data-testid': 'out' }, box.value ? String(box.value.truncated) : 'none'));
  };
  let nodes = render(view);
  dispatch(byId(nodes, 'label').props.onLayout, size(80, 20));
  nodes = render(view);
  assert.equal(byId(nodes, 'out').text, 'false');
  dispatch(byId(nodes, 'label').props.onLayout, JSON.stringify({ width: 80, height: 20, truncated: true }));
  assert.equal(hasLocalUpdates(), true, 'the same size, now cut');
  assert.equal(byId(render(view), 'out').text, 'true');
});

test('a box also holds its content\'s min- and max-content widths, and a change in them alone re-renders', () => {
  reset();
  const view = () => {
    const box = useBox();
    const fits = box.value && box.value.maxContentWidth <= box.value.width;
    return h('page', {}, h('view', { box, 'data-testid': 'title' }),
      h('text', { 'data-testid': 'out' }, box.value ? `${box.value.minContentWidth}-${box.value.maxContentWidth} ${fits ? 'one line' : 'wraps'}` : 'none'));
  };
  const measured = (width, min, max) => JSON.stringify({ width, height: 20, minContentWidth: min, maxContentWidth: max });
  let nodes = render(view);
  dispatch(byId(nodes, 'title').props.onLayout, measured(200, 64, 180));
  nodes = render(view);
  assert.equal(byId(nodes, 'out').text, '64-180 one line');
  dispatch(byId(nodes, 'title').props.onLayout, measured(200, 64, 180));
  assert.equal(hasLocalUpdates(), false);
  dispatch(byId(nodes, 'title').props.onLayout, measured(200, 64, 240));
  assert.equal(hasLocalUpdates(), true, 'longer content at the same size is news');
  assert.equal(byId(render(view), 'out').text, '64-240 wraps');
});

test('onLayout is the primitive: each of its elements takes it, with or without a box', () => {
  reset();
  const seen = [];
  const on = tag => box => seen.push([tag, box.width, box.height]);
  const view = () => {
    const box = useBox();
    return h('page', {},
      h('view', { onLayout: on('view'), box, 'data-testid': 'view' }),
      h('text', { onLayout: on('text'), 'data-testid': 'text' }, 'T'),
      h('scroll', { onLayout: on('scroll'), 'data-testid': 'scroll' }),
      h('vector', { onLayout: on('vector'), 'data-testid': 'vector', paths: [{ d: 'M0 0L1 1' }] }),
      h('text', { 'data-testid': 'out' }, String(box.value?.width)));
  };
  let nodes = render(view);
  for (const tag of ['view', 'text', 'scroll', 'vector']) dispatch(byId(nodes, tag).props.onLayout, size(10, 20));
  assert.deepEqual(seen, ['view', 'text', 'scroll', 'vector'].map(tag => [tag, 10, 20]));
  assert.equal(byId(render(view), 'out').text, '10');
  assert.equal(byId(nodes, 'out').props.onLayout, undefined, 'an element without the prop sends nothing');
});

test('onLayout and box refuse other elements and values', () => {
  reset();
  assert.throws(() => prepare(() => h('page', {}, h('image', { src: 'a.png', onLayout() {} })), { env: {} }), /VIEW_PROP/);
  assert.throws(() => prepare(() => h('page', {}, h('view', { onLayout: 1 })), { env: {} }), /VIEW_PROP: onLayout takes a function/);
  assert.throws(() => prepare(() => h('page', {}, h('view', { box: { value: null } })), { env: {} }), /VIEW_PROP: box takes the handle useBox/);
  assert.throws(() => prepare(() => { useBox('plot'); return h('page', {}); }, { env: {} }), /VIEW_PROP: useBox takes no arguments/);
});

const page = `import { useBox } from '@lingxia/view';
export function render() {
  const box = useBox();
  return <view><view box={box} data-testid="plot" className="h-40" /><text data-testid="out">{box.value ? box.value.width : 'none'}</text></view>;
}
`;

test('screen.layout delivers a box to a compiled page and re-renders it', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-box-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), page);
    const screen = await renderPage(join(root, 'page.tsx'));
    assert.equal(textOf(screen.getByTestId('out')), 'none');
    screen.layout(screen.getByTestId('plot'), { width: 343, height: 160 });
    assert.equal(textOf(screen.getByTestId('out')), '343');
  } finally { await rm(root, { recursive: true, force: true }); }
});

const contentPage = `import { useBox } from '@lingxia/view';
export function render() {
  const box = useBox();
  return <view><view box={box} data-testid="row" /><text data-testid="out">{box.value ? box.value.minContentWidth + '-' + box.value.maxContentWidth : 'none'}</text></view>;
}
`;

test('screen.layout passes the content widths it is given', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-box-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), contentPage);
    const screen = await renderPage(join(root, 'page.tsx'));
    screen.layout(screen.getByTestId('row'), { width: 200, height: 40, minContentWidth: 64, maxContentWidth: 300 });
    assert.equal(textOf(screen.getByTestId('out')), '64-300');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('a press hears the text with an id it landed on, and only a well-formed one', () => {
  reset();
  const heard = [];
  const view = () => h('page', {}, h('button', { 'data-testid': 'b', onClick: event => heard.push(event.text) }, h('text', { id: 'body' }, 'abc')));
  const nodes = render(view);
  const handle = byId(nodes, 'b').props.onClick;
  dispatch(handle, undefined, 1, { id: 'body', offset: 2 });
  dispatch(handle, undefined, 2);
  dispatch(handle, undefined, 3, { id: 'body', offset: 1.5 });
  assert.deepEqual({ ...heard[0] }, { id: 'body', offset: 2 });
  assert.deepEqual(heard.slice(1), [undefined, undefined]);
  assert.ok(Object.isFrozen(heard[0]));
});
