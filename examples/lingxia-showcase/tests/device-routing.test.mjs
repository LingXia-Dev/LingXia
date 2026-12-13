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
  const status = live(), orientation = live();
  const lx = createLxMock({ network: { status }, device: { orientation } });
  const mounted = await mount(devicePage, { lx });
  return { mounted, status, orientation };
}

test('a network listener subscribes once and stops on Stop, hide and unload', async () => {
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
  await f.mounted.unmount();
  assert.equal(f.status.size, 0);
});

test('orientation events are logged newest first, at most twenty', async () => {
  const f = await fixture();
  try {
    f.mounted.actions.watchOrientation();
    for (let i = 0; i < 25; i++) f.orientation.emit(i % 2 ? 'landscape' : 'portrait');
    assert.equal(f.mounted.data.orientationEvents.length, 20);
    assert.match(f.mounted.data.orientationEvents[0], /portrait$/);
    assert.equal(f.mounted.data.deviceOrientationValue, 'portrait');
    await f.mounted.hide();
    assert.equal(f.orientation.size, 0);
    assert.equal(f.mounted.data.orientationListening, false);
  } finally {
    await f.mounted.unmount();
  }
});
