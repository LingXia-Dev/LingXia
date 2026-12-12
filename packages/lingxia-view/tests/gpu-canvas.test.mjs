import { test } from 'node:test';
import assert from 'node:assert/strict';
import { h, prepare, commit, dispatch, reset } from '../src/internal.js';
import { runYields } from '../src/runtime/task.js';
import { runTimers } from '../src/runtime/timers.js';
import { gpuCanvasVisible, loseGpuCanvases, endPendingGpuContexts } from '../src/runtime/gpu-canvas.js';
import { decode } from './support/wire.mjs';

const render = view => { const out = decode(prepare(view, { env: {} })); commit(); return out; };
const layout = (width, height, scale = 3) => JSON.stringify({ width, height, minContentWidth: 0, maxContentWidth: 0, scale });
const settle = () => new Promise(resolve => setImmediate(resolve));
// One host task: the next-task queue runs, then its microtasks.
const task = async () => { runYields(); await settle(); };
const tasks = async (n = 4) => { for (let i = 0; i < n; i++) await task(); };

function page(t, props = {}) {
  const log = [], warnings = [], failures = [];
  globalThis.__lingxiaWarn = message => warnings.push(message);
  globalThis.__lingxiaCanvasFailed = message => failures.push(message);
  t.after(() => { delete globalThis.__lingxiaWarn; delete globalThis.__lingxiaCanvasFailed; gpuCanvasVisible(false); reset(); });
  const state = { props, shown: true, events: [], contexts: [] };
  const view = () => h('page', {}, state.shown
    ? h('canvas', { context: 'webgpu', 'aria-label': 'Game', 'data-testid': 'g', onContext: state.onContext, ...state.props })
    : h('view', {}));
  state.onContext = event => {
    log.push(`open ${event.width}x${event.height}@${event.scale} ${event.canvas.width}x${event.canvas.height}`);
    state.contexts.push(event);
    event.signal.addEventListener('abort', () => log.push(`abort ${state.contexts.indexOf(event)}`));
    return state.result ? state.result(event) : () => log.push(`dispose ${state.contexts.indexOf(event)}`);
  };
  state.render = () => render(view);
  state.layout = (width, height, scale) => {
    const nodes = state.render();
    dispatch(nodes.find(node => node.testId === 'g').props.onLayout, layout(width, height, scale));
  };
  return { log, warnings, failures, state };
}

test('onContext opens once the page is about to show and the canvas has a box, at the capped scale', async t => {
  const { log, state } = page(t);
  state.layout(100, 50);
  await tasks();
  assert.deepEqual(log, [], 'a hidden page opens nothing');
  gpuCanvasVisible(true);
  assert.deepEqual(log, [], 'the open is a next task, not the visibility call');
  await tasks();
  assert.deepEqual(log, ['open 100x50@2 200x100'], 'maxScale defaults to 2 on a 3x screen');
  state.render();
  await tasks();
  assert.equal(log.length, 1, 'a context per canvas, not per render');
  const event = state.contexts[0];
  const context = event.canvas.getContext('webgpu');
  assert.equal(context?.constructor.name, 'GPUCanvasContext');
  assert.equal(event.canvas.getContext('webgpu'), context, 'one context per canvas');
  assert.equal(context.canvas, event.canvas);
  assert.ok(event.canvas instanceof globalThis.EventTarget || typeof event.canvas.addEventListener === 'function');
});

test('a lost device ends a pending onContext of its page with one replacement, and leaves a settled one', async t => {
  const { log, state } = page(t);
  let finish;
  state.result = () => new Promise(resolve => { finish = resolve; });
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  assert.equal(endPendingGpuContexts('its device was lost'), 1);
  assert.equal(endPendingGpuContexts('again'), 0, 'a second loss queues nothing');
  await tasks();
  assert.deepEqual(log, ['open 10x10@1 10x10', 'abort 0']);
  state.result = null;
  finish(() => log.push('late dispose 0'));
  await tasks();
  assert.deepEqual(log, ['open 10x10@1 10x10', 'abort 0', 'late dispose 0', 'open 10x10@1 10x10']);
  assert.equal(endPendingGpuContexts('lost'), 0, 'the replacement settled');
});

test('an empty box opens nothing until it has a size', async t => {
  const { log, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(0, 40);
  await tasks();
  assert.deepEqual(log, []);
  state.layout(10, 40, 1);
  await tasks();
  assert.deepEqual(log, ['open 10x40@1 10x40']);
});

test('onResize coalesces, waits for a pending onContext, never repeats its size, and follows maxScale', async t => {
  const { log, state } = page(t);
  const resizes = [];
  state.props = { onResize: event => resizes.push(`${event.width}x${event.height}@${event.scale}`) };
  let finish;
  state.result = () => new Promise(resolve => { finish = resolve; });
  gpuCanvasVisible(true);
  state.layout(100, 50, 2);
  await tasks();
  assert.equal(log.length, 1);
  state.layout(120, 50, 2);
  state.layout(140, 50, 2);
  await tasks();
  assert.deepEqual(resizes, [], 'held while pending');
  assert.deepEqual([state.contexts[0].canvas.width, state.contexts[0].canvas.height], [200, 100], 'the size stays at the event\'s');
  finish();
  await tasks();
  assert.deepEqual(resizes, ['140x50@2'], 'the latest, once settled');
  state.layout(140, 50, 2);
  await tasks();
  assert.deepEqual(resizes, ['140x50@2'], 'the same size is not repeated');
  state.props = { ...state.props, maxScale: 1 };
  state.render();
  await tasks();
  assert.deepEqual(resizes, ['140x50@2', '140x50@1'], 'a maxScale change resizes');
  assert.deepEqual([state.contexts[0].canvas.width, state.contexts[0].canvas.height], [140, 50]);
});

test('a resize while hidden waits for the show', async t => {
  const { state } = page(t);
  const resizes = [];
  state.props = { onResize: event => resizes.push(event.width) };
  gpuCanvasVisible(true);
  state.layout(100, 50, 1);
  await tasks();
  gpuCanvasVisible(false);
  state.layout(80, 50, 1);
  await tasks();
  assert.deepEqual(resizes, []);
  gpuCanvasVisible(true);
  await tasks();
  assert.deepEqual(resizes, [80]);
});

test('size writes within 1 px are kept silently; further off is ignored and reported, naming the canvas', async t => {
  const { warnings, state } = page(t);
  const resizes = [];
  state.props = { onResize: event => resizes.push(event.width) };
  gpuCanvasVisible(true);
  state.layout(100, 50, 1);
  await tasks();
  const { canvas } = state.contexts[0];
  canvas.width = 101;
  assert.equal(canvas.width, 101);
  assert.deepEqual(warnings, []);
  state.layout(100, 50, 1);
  await tasks();
  assert.deepEqual(resizes, [], 'a kept write is no resize');
  canvas.height = 52;
  assert.equal(canvas.height, 50);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /^VIEW_WEBGPU: WebGPU canvas "Game" set its height to 52 px, its box is 50 px.*the runtime sets the canvas size/);
});

test('a size write within 1 px takes effect while onContext is pending', async t => {
  const { warnings, state } = page(t);
  let finish;
  state.result = () => new Promise(resolve => { finish = resolve; });
  gpuCanvasVisible(true);
  state.layout(100.25, 50, 2);
  await tasks();
  const { canvas } = state.contexts[0];
  assert.equal(canvas.width, 201, 'the box at scale, rounded');
  // three sizes its depth buffer to floor(width × pixelRatio): the canvas must follow it.
  canvas.width = Math.floor(100.25 * 2);
  assert.equal(canvas.width, 200);
  assert.deepEqual(warnings, []);
  finish();
  await tasks();
  assert.equal(canvas.width, 200, 'kept after settle');
});

for (const [height, scale] of [[679, 1.5], [650, 1.75]]) {
  test(`a queued layout cannot reject the engine's first frame at scale ${scale}`, async t => {
    const { warnings, state } = page(t);
    let finish;
    state.result = () => new Promise(resolve => { finish = resolve; });
    const resizes = [];
    state.props = { maxScale: scale, onResize: event => resizes.push(event.height) };
    gpuCanvasVisible(true);
    state.layout(390, height, 2);
    await tasks();
    const event = state.contexts[0];
    // Host chrome changes the box while the engine is awaiting its device.
    state.layout(390, height - 38, 2);
    await tasks();
    const { canvas } = event;
    const depthHeight = Math.floor(event.height * event.scale);
    canvas.height = depthHeight;
    assert.equal(canvas.height, depthHeight);
    assert.deepEqual(warnings, []);
    finish();
    await tasks();
    assert.deepEqual(resizes, [height - 38]);
    assert.equal(canvas.height, Math.round((height - 38) * scale));
    canvas.height = depthHeight;
    assert.equal(warnings.length, 1, 'the old size stops being valid once resize is delivered');
  });
}

test('getContext for WebGL answers null and reports it; 2d answers null silently', async t => {
  const { warnings, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  const { canvas } = state.contexts[0];
  assert.equal(canvas.getContext('webgl2'), null);
  assert.equal(canvas.getContext('2d'), null);
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /^VIEW_WEBGPU: WebGPU canvas "Game" asked for getContext\('webgl2'\).*use three\/webgpu/);
});

test('close aborts first and disposes as a separate task; a pending close disposes at settle', async t => {
  const { log, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  state.shown = false;
  state.render();
  assert.deepEqual(log.slice(1), [], 'nothing runs inside the commit');
  await task();
  assert.deepEqual(log.slice(1), ['abort 0']);
  await task();
  assert.deepEqual(log.slice(1), ['abort 0', 'dispose 0']);

  let finish;
  state.result = () => new Promise(resolve => { finish = resolve; });
  state.shown = true;
  state.layout(10, 10, 1);
  await tasks();
  state.shown = false;
  state.render();
  await tasks();
  assert.deepEqual(log.slice(3), ['open 10x10@1 10x10', 'abort 1']);
  finish(() => log.push('dispose 1'));
  await tasks();
  assert.deepEqual(log.slice(5), ['dispose 1']);
});

test('a loss disposes, then one replacement opens at the next show; a second loss queues none', async t => {
  const { log, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  gpuCanvasVisible(false);
  assert.equal(loseGpuCanvases(), 1);
  assert.equal(loseGpuCanvases(), 0, 'a replacement already waits');
  await tasks();
  assert.deepEqual(log, ['open 10x10@1 10x10', 'abort 0', 'dispose 0'], 'no replacement while hidden');
  gpuCanvasVisible(true);
  await tasks();
  assert.deepEqual(log.slice(3), ['open 10x10@1 10x10']);
});

test("a replacement context opens with the latest render's onContext", async t => {
  const { log, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  const first = state.onContext;
  state.onContext = event => { log.push('latest'); return first(event); };
  state.render();
  await tasks();
  assert.deepEqual(log, ['open 10x10@1 10x10'], 'a new handler leaves the live context running');
  assert.equal(loseGpuCanvases(), 1);
  await tasks();
  assert.deepEqual(log.slice(1), ['abort 0', 'dispose 0', 'latest', 'open 10x10@1 10x10']);
});

test('a close cancels a waiting replacement', async t => {
  const { log, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  gpuCanvasVisible(false);
  loseGpuCanvases();
  state.shown = false;
  state.render();
  gpuCanvasVisible(true);
  await tasks();
  assert.deepEqual(log, ['open 10x10@1 10x10', 'abort 0', 'dispose 0']);
});

test('a loss inside a handler disposes only after it returns', async t => {
  const { log, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  loseGpuCanvases();
  log.push('handler returns');
  await tasks();
  assert.deepEqual(log.slice(1, 4), ['handler returns', 'abort 0', 'dispose 0']);
});

test('a rejection after abort is not reported; one before is VIEW_CANVAS and the canvas stays empty', async t => {
  const { log, failures, state } = page(t);
  state.result = event => new Promise((_, reject) => event.signal.addEventListener('abort', () => reject(event.signal.reason)));
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  loseGpuCanvases();
  await tasks();
  assert.deepEqual(failures, []);
  assert.equal(log.filter(line => line.startsWith('open')).length, 2, 'the replacement opens');
  state.result = () => Promise.reject(Error('no adapter'));
  state.shown = false; state.render(); await tasks();
  state.shown = true; state.layout(10, 10, 1); await tasks();
  assert.equal(failures.length, 1);
  assert.match(failures[0], /^VIEW_CANVAS: onContext of WebGPU canvas "Game" threw: no adapter/);
});

test('a pending onContext 10 s of shown time after its context ended is abandoned; its late settle disposes', async t => {
  const { log, warnings, state } = page(t);
  let finish;
  state.result = () => new Promise(resolve => { finish = resolve; });
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  const first = finish;
  loseGpuCanvases();
  await tasks();
  runTimers(9999);
  await tasks();
  assert.equal(log.filter(line => line.startsWith('open')).length, 1, 'one in flight before 10 s');
  runTimers(10000);
  await tasks();
  assert.equal(log.filter(line => line.startsWith('open')).length, 2, 'the replacement opens');
  assert.match(warnings.at(-1), /^VIEW_WEBGPU: onContext of WebGPU canvas "Game" was still pending 10 s.*pass event.signal to loaders/);
  first(() => log.push('late dispose'));
  await tasks();
  assert.ok(log.includes('late dispose'));
});

test('a changed context on a mounted canvas is ignored and reported once', async t => {
  const { warnings, state } = page(t);
  gpuCanvasVisible(true);
  state.layout(10, 10, 1);
  await tasks();
  state.props = { context: undefined, onContext: undefined };
  state.render();
  state.render();
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /^VIEW_WEBGPU: WebGPU canvas "Game" changed its context.*give the canvas a new key/);
});
