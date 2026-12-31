import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { h, prepare, commit, dispatch, reset } from '../src/internal.js';
import { render as renderPage, textOf } from '@lingxia/view/testing/wire';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const byId = (nodes, id) => nodes.find(node => node.testId === id);

test('onPointer hears each event as a frozen object with its timeStamp; pointerAxis travels only when it is not both', () => {
  reset();
  const seen = [];
  const view = () => h('page', {},
    h('view', { onPointer: event => seen.push(event), 'data-testid': 'both' }),
    h('vector', { onPointer() {}, pointerAxis: 'x', 'data-testid': 'x', paths: [{ d: 'M0 0L1 1' }] }),
    h('button', { onPointer() {}, pointerAxis: 'y', 'data-testid': 'y' }, 'B'),
    h('view', { onPointer() {}, pointerAxis: 'none', pointerHold: true, 'data-testid': 'none' }),
    h('view', { 'data-testid': 'plain' }));
  const nodes = render(view);
  assert.equal(byId(nodes, 'both').props.pointerAxis, undefined);
  assert.equal(byId(nodes, 'x').props.pointerAxis, 'x');
  assert.equal(byId(nodes, 'y').props.pointerAxis, 'y');
  assert.equal(byId(nodes, 'none').props.pointerAxis, 'none');
  assert.equal(byId(nodes, 'none').props.pointerHold, 1);
  assert.equal(byId(nodes, 'both').props.pointerHold, undefined);
  assert.equal(byId(nodes, 'plain').props.onPointer, undefined, 'an element without the prop sends nothing');
  // The host's own keys reach the page under the web's names, every modifier key present.
  const event = { phase: 'move', x: 12.5, y: -3, width: 300, height: 120, pointer: 'touch', button: 'primary', shift: true };
  assert.equal(dispatch(byId(nodes, 'both').props.onPointer, JSON.stringify(event), 1234), true);
  assert.deepEqual(seen, [{ phase: 'move', x: 12.5, y: -3, width: 300, height: 120, pointerType: 'touch', button: 'primary',
    shiftKey: true, altKey: false, metaKey: false, ctrlKey: false, timeStamp: 1234 }]);
  assert.ok(Object.isFrozen(seen[0]));
});

test('a removed pointer observer hears each outstanding end after commits run ahead', () => {
  reset();
  const seen = [];
  const view = () => h('page', {}, h('view', { 'data-testid': 'pad', onPointer: e => seen.push([e.phase, e.pointerId]) }));
  const handle = byId(render(view), 'pad').props.onPointer;
  const send = (phase, pointerId, detail = { previous: true }) => dispatch(handle, JSON.stringify({ phase, pointerId }), 1, detail);
  send('down', 1, null);
  send('down', 2, null);
  const remove = () => render(() => h('page', {}));
  for (let i = 0; i < 4; i++) remove();
  assert.equal(send('down', 3), false, 'an element that is gone begins nothing');
  send('cancel', 1);
  remove();
  send('up', 2);
  assert.equal(send('cancel', 2), false);
  assert.deepEqual(seen, [['down', 1], ['down', 2], ['cancel', 1], ['up', 2]]);
});

test('a held press keeps a few handles however often the page renders, and its end is heard', () => {
  reset();
  const ended = [], handles = [];
  const view = () => h('page', {}, h('view', { 'data-testid': 'pad', onPointer: e => { if (e.phase === 'up') ended.push(e.pointerId); } }));
  const draw = () => handles.push(byId(render(view), 'pad').props.onPointer);
  const send = (handle, phase, pointerId, detail) => dispatch(handle, JSON.stringify({ phase, pointerId }), 1, detail);
  draw();
  for (let i = 0; i < 3000; i++) send(handles[0], 'down', i);
  while (handles.length < 3000) draw();
  for (let i = 0; i < 4; i++) render(() => h('page', {}));
  // One end through each handle: only a kept one passes it on.
  handles.forEach((handle, i) => send(handle, 'up', i, { previous: true }));
  assert.deepEqual(ended, [2997, 2998, 2999]);
});

test('onPointer and pointerAxis refuse other elements and values', () => {
  reset();
  const page = node => () => prepare(() => h('page', {}, node()), { env: {} });
  assert.throws(page(() => h('text', { onPointer() {} }, 'T')), /VIEW_PROP: onPointer is not a property of <text>/);
  assert.throws(page(() => h('view', { onPointer: true })), /VIEW_PROP: onPointer takes a function/);
  assert.throws(page(() => h('view', { pointerAxis: 'x' })), /VIEW_PROP: pointerAxis needs onPointer or onWheel on the same element; add one or remove pointerAxis/);
  assert.throws(page(() => h('view', { onPointer() {}, pointerAxis: 'z' })), /VIEW_PROP: pointerAxis must be "x", "y", "both" or "none"/);
});

test('an onAdjust element reports the value its steps change; other elements may not', () => {
  reset();
  const node = byId(render(() => h('page', {}, h('view', { onAdjust() {}, 'aria-label': 'Sales', 'aria-valuenow': 2, 'aria-valuemin': 0,
    'aria-valuemax': 11, 'aria-valuetext': 'March: 42', 'data-testid': 'plot' }))), 'plot');
  assert.equal(node.props.ariaValueNow, 2);
  assert.equal(node.props.ariaValueMax, 11);
  assert.equal(node.props.ariaValueText, 'March: 42');
  assert.throws(() => prepare(() => h('page', {}, h('view', { 'aria-valuenow': 2 })), { env: {} }),
    /VIEW_PROP: aria-valuenow, -valuemin, -valuemax and -valuetext belong on role="progressbar", "spinbutton" or "combobox", or an onAdjust element/);
});

const page = `import { useLocal } from '@lingxia/view';
export function render() {
  const at = useLocal('none');
  return <view>
    <view data-testid="plot" className="h-40" pointerAxis="x" onPointer={e => at.set(e.button + ' ' + e.phase + ' ' + Math.round(e.x / e.width * 100) + '%')} />
    <text data-testid="out">{at.value}</text>
  </view>;
}
`;

test('screen.pointer delivers an event to a compiled page and re-renders it', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-pointer-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), page);
    const screen = await renderPage(join(root, 'page.tsx'));
    screen.pointer(screen.getByTestId('plot'), { phase: 'move', x: 80, y: 10, width: 320, height: 160 });
    assert.equal(textOf(screen.getByTestId('out')), 'primary move 25%');
  } finally { await rm(root, { recursive: true, force: true }); }
});

test('multiPointer, onPinch and onWheel travel as their own fields; each handler hears a frozen event', () => {
  reset();
  const pinches = [], wheels = [];
  const nodes = render(() => h('page', {},
    h('canvas', { multiPointer: true, middleButton: true, onPointer() {}, 'aria-label': 'Game', 'data-testid': 'pads' }),
    h('view', { onPinch: event => pinches.push(event), 'aria-label': 'Chart', 'data-testid': 'chart' }),
    h('view', { onWheel: event => wheels.push(event), pointerAxis: 'y', 'data-testid': 'board' })));
  assert.equal(byId(nodes, 'pads').props.multiPointer, 1);
  assert.equal(byId(nodes, 'pads').props.middleButton, 1);
  assert.equal(byId(nodes, 'board').props.pointerAxis, 'y', 'pointerAxis keeps an axis for onWheel too');
  const pinch = { phase: 'move', x: 10, y: 20, pageX: 30, pageY: 40, width: 300, height: 200, scale: 1.25, dx: 2, dy: -1, pointer: 'trackpad', timeStamp: 7 };
  assert.equal(dispatch(byId(nodes, 'chart').props.onPinch, JSON.stringify(pinch)), true);
  const wheel = { phase: 'start', x: 1, y: 2, pageX: 3, pageY: 4, width: 300, height: 200, dx: 0, dy: 48, momentum: false, meta: true, timeStamp: 8 };
  assert.equal(dispatch(byId(nodes, 'board').props.onWheel, JSON.stringify(wheel)), true);
  assert.deepEqual(pinches, [{ phase: 'move', x: 10, y: 20, pageX: 30, pageY: 40, width: 300, height: 200, scale: 1.25, panX: 2, panY: -1, source: 'trackpad', timeStamp: 7 }]);
  assert.deepEqual(wheels, [{ phase: 'start', x: 1, y: 2, pageX: 3, pageY: 4, width: 300, height: 200, deltaX: 0, deltaY: 48, momentum: false,
    shiftKey: false, altKey: false, metaKey: true, ctrlKey: false, timeStamp: 8 }]);
  assert.ok(Object.isFrozen(pinches[0]) && Object.isFrozen(wheels[0]));
});

test('the pointer, pinch and wheel props refuse what section 9 refuses', () => {
  reset();
  const page = node => () => prepare(() => h('page', {}, node()), { env: {} });
  assert.throws(page(() => h('view', { middleButton: true })), /VIEW_PROP: middleButton needs onPointer on the same element/);
  assert.throws(page(() => h('view', { onPointer() {}, middleButton: 1 })), /VIEW_PROP: middleButton is a boolean/);
  assert.throws(page(() => h('view', { multiPointer: true })), /VIEW_PROP: multiPointer needs onPointer on the same element/);
  assert.throws(page(() => h('view', { onPointer() {}, multiPointer: 1 })), /VIEW_PROP: multiPointer is a boolean/);
  assert.throws(page(() => h('view', { onPointer() {}, multiPointer: true, onPinch() {}, 'aria-label': 'Map' })),
    /VIEW_PROP: two fingers are either two pointers \(multiPointer\) or one pinch \(onPinch\); keep one/);
  assert.throws(page(() => h('view', { pointerHold: true })), /VIEW_PROP: pointerHold needs onPointer on the same element/);
  assert.throws(page(() => h('view', { onPointer() {}, pointerHold: 'yes' })), /VIEW_PROP: pointerHold is a boolean/);
  assert.throws(page(() => h('view', { onPointer() {}, pointerHold: true, onContextMenu() {} })),
    /VIEW_PROP: a long press is either a hold \(pointerHold\) or a menu request \(onContextMenu\); keep one/);
  assert.throws(page(() => h('view', { onPinch() {} })), /VIEW_PROP: onPinch needs aria-label/);
  assert.throws(page(() => h('view', { onWheel: 'down' })), /VIEW_PROP: onWheel takes a function/);
  assert.throws(page(() => h('button', { onPinch() {}, 'aria-label': 'Zoom' }, 'B')), /VIEW_PROP: onPinch is not a property of <button>; wrap it in a <view>/);
  assert.throws(page(() => h('scroll', { onWheel() {} })), /VIEW_PROP: onWheel is not a property of <scroll>; wrap it in a <view>/);
  assert.throws(page(() => h('button', { onClick() {}, 'aria-label': 'Open' }, h('view', { onPinch() {}, 'aria-label': 'Photo' }))),
    /VIEW_BUTTON: onPinch cannot sit inside a pressable control/);
});

const zoomPage = `import { useLocal } from '@lingxia/view';
export function render() {
  const zoom = useLocal(1), moved = useLocal(0), ids = useLocal('');
  return <view>
    <view data-testid="stage" aria-label="Photo" className="h-40" onPinch={e => { if (e.phase === 'move') zoom.set(zoom.value * e.scale); }}
      onWheel={e => moved.set(moved.value + e.deltaY)} />
    <canvas data-testid="pads" aria-label="Pads" multiPointer onPointer={e => ids.set(ids.value + e.phase[0] + e.pointerId + (e.samples ? ':' + e.samples.length : '') + (e.timeStamp > 0 ? '' : '?'))} />
    <text data-testid="out">{zoom.value.toFixed(2)} {moved.value} {ids.value}</text>
  </view>;
}
`;

test('screen.pinch, screen.wheel and screen.pointer with an id reach a compiled page', async () => {
  const root = await mkdtemp(join(tmpdir(), 'lingxia-view-pinch-'));
  try {
    await writeFile(join(root, 'lxapp.json'), '{}');
    await writeFile(join(root, 'page.tsx'), zoomPage);
    const screen = await renderPage(join(root, 'page.tsx'));
    const stage = () => screen.getByTestId('stage'), pads = () => screen.getByTestId('pads');
    screen.pinch(stage(), { phase: 'start', x: 160, y: 80, width: 320, height: 160 });
    screen.pinch(stage(), { x: 160, y: 80, width: 320, height: 160, scale: 2 });
    screen.pinch(stage(), { x: 160, y: 80, width: 320, height: 160, scale: 1.5 });
    screen.wheel(stage(), { x: 10, y: 10, width: 320, height: 160, deltaY: 48 });
    screen.pointer(pads(), { phase: 'down', x: 1, y: 1, width: 100, height: 100 });
    screen.pointer(pads(), { phase: 'down', pointerId: 1, x: 50, y: 1, width: 100, height: 100 });
    const samples = [{ x: 2, y: 1, timeStamp: screen.now - 8 }, { x: 3, y: 1, timeStamp: screen.now }];
    screen.pointer(pads(), { phase: 'move', x: 3, y: 1, width: 100, height: 100, samples });
    assert.equal(textOf(screen.getByTestId('out')), '3.00 48 d0d1m0:2');
  } finally { await rm(root, { recursive: true, force: true }); }
});
