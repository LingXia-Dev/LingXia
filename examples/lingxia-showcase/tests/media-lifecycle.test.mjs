import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bundlePage, mountPage } from './page-harness.mjs';

const source = bundlePage('../lxapp/pages/media/index.ts');

function deferred() {
  let resolve, reject;
  const promise = new Promise((a, b) => { resolve = a; reject = b; });
  return { promise, resolve, reject };
}

/** A compression task that reports progress on demand and fails `E_ABORT` once canceled or its signal aborts. */
function compressionTask(signal) {
  const steps = [], result = deferred();
  const task = {
    cancels: 0,
    result: result.promise,
    step(fraction) { steps.shift()?.resolve({ value: { fraction }, done: false }); },
    finish(value) { result.resolve(value); steps.shift()?.resolve({ done: true }); },
    cancel() {
      task.cancels++;
      const abort = Object.assign(new Error('canceled'), { code: 'E_ABORT' });
      result.reject(abort);
      steps.shift()?.reject(abort);
    },
    [Symbol.asyncIterator]() { return { next: () => { const step = deferred(); steps.push(step); return step.promise; } }; },
  };
  result.promise.catch(() => {});
  signal?.addEventListener('abort', () => task.cancel());
  return task;
}

function fixture() {
  const tasks = [], previews = [];
  const lx = {
    media: {
      compressVideo(path, options) { const task = compressionTask(options.signal); tasks.push(task); return task; },
      preview(options) { const completed = deferred(); previews.push({ options, completed }); options.signal.addEventListener('abort', () => completed.reject(Object.assign(new Error('aborted'), { code: 'E_ABORT' }))); return { completed: completed.promise }; },
    },
  };
  const page = mountPage(source, { lx, console });
  return { page, tasks, previews };
}

const collect = async (stream) => { const seen = []; for await (const item of stream) seen.push(item); return seen; };

test('a mode alias in the open params picks the page mode', () => {
  const f = fixture();
  f.page.onLoad({ type: 'videoThumbnail' });
  assert.equal(f.page.data.mode, 'VideoTools');
  f.page.onLoad({ type: 'nonsense' });
  assert.equal(f.page.data.mode, 'Pictures');
});

test('video compression streams its progress and returns the result', async () => {
  const f = fixture();
  const stream = f.page.compressVideo({ path: 'lx://temp/in.mp4', options: { quality: 'low' } });
  const seen = collect(stream);
  await new Promise(resolve => setImmediate(resolve));
  f.tasks[0].step(0.25);
  await new Promise(resolve => setImmediate(resolve));
  f.tasks[0].finish({ path: 'lx://temp/out.mp4' });
  assert.deepEqual(await seen, [25]);
});

test('cancel, hide and unload each stop the running compression and preview', async () => {
  for (const stop of ['cancel', 'hide', 'unload']) {
    const f = fixture();
    const compressing = collect(f.page.compressVideo({ path: 'lx://temp/in.mp4', options: {} }));
    const previewing = f.page.preview({ sources: [{ path: 'lx://temp/a.jpg' }], advance: 'manual' });
    await new Promise(resolve => setImmediate(resolve));
    if (stop === 'cancel') { f.page.cancelCompression(); f.page.cancelPreview(); }
    if (stop === 'hide') f.page.onHide();
    if (stop === 'unload') f.page.onUnload();
    await assert.rejects(compressing, { code: 'E_ABORT' }, stop);
    await assert.rejects(previewing, { code: 'E_ABORT' }, stop);
    assert.ok(f.tasks[0].cancels >= 1, stop);
  }
});

test('a second preview closes the first', async () => {
  const f = fixture();
  const first = f.page.preview({ sources: [{ path: 'lx://temp/a.jpg' }], advance: 'manual' });
  const second = f.page.preview({ sources: [{ path: 'lx://temp/a.jpg' }, { path: 'lx://temp/b.jpg' }], advance: 'next', showIndexIndicator: false });
  await assert.rejects(first, { code: 'E_ABORT' });
  assert.equal(f.previews[1].options.sources.length, 2);
  assert.equal(f.previews[1].options.showIndexIndicator, false);
  f.previews[1].completed.resolve({ reason: 'closed', index: 1, source: { path: 'lx://temp/b.jpg', type: 'image' } });
  assert.equal((await second).index, 1);
});
