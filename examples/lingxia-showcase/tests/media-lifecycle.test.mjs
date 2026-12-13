import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createLxMock, mount } from '../lxapp/node_modules/@lingxia/logic/testing.js';
import mediaPage from '../lxapp/pages/media/index.ts';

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

async function fixture() {
  const tasks = [], previews = [];
  const lx = createLxMock({
    media: {
      compressVideo(path, options) { const task = compressionTask(options.signal); tasks.push(task); return task; },
      preview(sources, options) {
        const result = deferred();
        previews.push({ sources, options, result });
        options.signal.addEventListener('abort', () => result.reject(Object.assign(new Error('aborted'), { code: 'E_ABORT' })));
        return { result: result.promise };
      },
    },
  });
  const mounted = await mount(mediaPage, { lx });
  return { mounted, tasks, previews };
}

const collect = async (stream) => { const seen = []; for await (const item of stream) seen.push(item); return seen; };

test('video compression streams its progress and returns the result', async () => {
  const f = await fixture();
  try {
    const stream = f.mounted.actions.compressVideo({ path: 'lx://temp/in.mp4', options: { quality: 'low' } });
    const seen = collect(stream);
    await new Promise(resolve => setImmediate(resolve));
    f.tasks[0].step(0.25);
    await new Promise(resolve => setImmediate(resolve));
    f.tasks[0].finish({ path: 'lx://temp/out.mp4' });
    assert.deepEqual(await seen, [25]);
  } finally {
    await f.mounted.unmount();
  }
});

test('cancel, hide and unload each stop the running compression and preview', async () => {
  for (const stop of ['cancel', 'hide', 'unload']) {
    const f = await fixture();
    try {
      const compressing = collect(f.mounted.actions.compressVideo({ path: 'lx://temp/in.mp4', options: {} }));
      const previewing = f.mounted.actions.preview({ sources: [{ path: 'lx://temp/a.jpg' }], advance: 'wait' });
      await new Promise(resolve => setImmediate(resolve));
      if (stop === 'cancel') { f.mounted.actions.cancelCompression(); f.mounted.actions.cancelPreview(); }
      if (stop === 'hide') await f.mounted.hide();
      if (stop === 'unload') await f.mounted.unmount();
      await assert.rejects(compressing, { code: 'E_ABORT' }, stop);
      await assert.rejects(previewing, { code: 'E_ABORT' }, stop);
      assert.ok(f.tasks[0].cancels >= 1, stop);
    } finally {
      await f.mounted.unmount();
    }
  }
});

test('a second preview closes the first', async () => {
  const f = await fixture();
  try {
    const first = f.mounted.actions.preview({ sources: [{ path: 'lx://temp/a.jpg' }], advance: 'wait' });
    const second = f.mounted.actions.preview({ sources: [{ path: 'lx://temp/a.jpg' }, { path: 'lx://temp/b.jpg' }], advance: 'next', showIndexIndicator: false });
    await assert.rejects(first, { code: 'E_ABORT' });
    assert.equal(f.previews[1].sources.length, 2);
    assert.equal(f.previews[1].options.showIndexIndicator, false);
    f.previews[1].result.resolve({ reason: 'user', index: 1, source: { path: 'lx://temp/b.jpg', kind: 'image' } });
    assert.equal((await second).index, 1);
  } finally {
    await f.mounted.unmount();
  }
});
