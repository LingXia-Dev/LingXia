import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createLxMock, mount } from '../lxapp/node_modules/@lingxia/logic/testing.js';
import devicePage from '../lxapp/pages/device/index.ts';

/** A host Live whose watchers stop when their signal aborts, as `lx` subscriptions do. */
function live() {
  const watchers = new Set();
  return {
    get size() { return watchers.size; },
    emit(value) { for (const watcher of watchers) watcher(value); },
    watch(callback, { signal } = {}) {
      watchers.add(callback);
      const stop = () => watchers.delete(callback);
      signal?.addEventListener('abort', stop, { once: true });
      return stop;
    },
  };
}

async function fixture() {
  const status = live();
  const lx = createLxMock({ network: { status } });
  const mounted = await mount(devicePage, { lx });
  return { mounted, status };
}

test('a network listener subscribes once and stops on Stop, hide and unload', async t => {
  const f = await fixture();
  f.mounted.actions.watchNetworkStatus();
  f.mounted.actions.watchNetworkStatus();
  assert.equal(f.status.size, 1);
  f.status.emit({ networkType: 'wifi' });
  assert.equal(f.mounted.data.networkChange.networkType, 'wifi');
  for (const stop of [
    () => f.mounted.actions.unwatchNetworkStatus(),
    () => f.mounted.hide(),
  ]) {
    f.mounted.actions.watchNetworkStatus();
    await stop();
    assert.equal(f.status.size, 0);
    assert.equal(f.mounted.data.networkListening, false);
  }
  f.mounted.actions.watchNetworkStatus();
  assert.equal(f.status.size, 1);
  const warn = t.mock.method(console, 'warn', () => {});
  await f.mounted.unmount();
  assert.equal(f.status.size, 0);
  assert.deepEqual(warn.mock.calls.map(call => call.arguments[0]), []);
});

test('the orientation target belongs to the page lock', async () => {
  const f = await fixture();
  try {
    f.mounted.actions.lockOrientation('landscape');
    assert.equal(f.mounted.orientation, 'landscape');
    assert.equal(f.mounted.data.orientationLock, 'landscape');
  } finally {
    await f.mounted.unmount();
  }
});
