import { test } from 'node:test';
import assert from 'node:assert/strict';
import { bundlePage, mountPage } from './page-harness.mjs';

const source = bundlePage('../lxapp/pages/device/index.ts');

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

function fixture() {
  const status = live(), orientation = live();
  const lx = { network: { status }, device: { orientation } };
  return { page: mountPage(source, { lx }), status, orientation };
}

test('a network listener subscribes once and stops on Stop, hide and unload', () => {
  const f = fixture();
  f.page.watchNetworkStatus();
  f.page.watchNetworkStatus();
  assert.equal(f.status.size, 1);
  f.status.emit({ networkType: 'wifi' });
  assert.equal(f.page.data.networkChange.networkType, 'wifi');
  for (const stop of [() => f.page.unwatchNetworkStatus(), () => f.page.onHide(), () => f.page.onUnload()]) {
    f.page.watchNetworkStatus();
    stop();
    assert.equal(f.status.size, 0);
  }
  assert.equal(f.page.data.networkListening, false);
});

test('orientation events are logged newest first, at most twenty', () => {
  const f = fixture();
  f.page.watchOrientation();
  for (let i = 0; i < 25; i++) f.orientation.emit(i % 2 ? 'landscape' : 'portrait');
  assert.equal(f.page.data.orientationEvents.length, 20);
  assert.match(f.page.data.orientationEvents[0], /portrait$/);
  assert.equal(f.page.data.deviceOrientationValue, 'portrait');
  f.page.onHide();
  assert.equal(f.orientation.size, 0);
  assert.equal(f.page.data.orientationListening, false);
});
