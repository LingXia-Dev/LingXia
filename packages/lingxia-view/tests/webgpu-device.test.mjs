import { test } from 'node:test';
import assert from 'node:assert/strict';
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
import { runYields, setPageTasks } from '../src/runtime/task.js';
import { runTimers, resetTimers } from '../src/runtime/timers.js';
import { gpu, interfaces, loseGpu, resetGpuDevices, liveDevices } from '../src/runtime/webgpu/index.js';
import { Ids, track } from '../src/runtime/webgpu/ids.js';
import { u32, u64, i32, double, float, enforceRange } from '../src/runtime/webgpu/idl.js';

setFlagsFromString('--expose-gc');
const gc = runInNewContext('gc');
const settle = () => new Promise(resolve => setImmediate(resolve));
// Drives page tasks until `promise` settles.
async function done(promise) {
  let state = 'pending', value;
  promise.then(v => { state = 'ok'; value = v; }, e => { state = 'error'; value = e; });
  for (let i = 0; i < 50 && state === 'pending'; i++) { runYields(); await settle(); }
  if (state === 'error') throw value;
  return value;
}
const name = promise => done(promise).then(() => 'ok', error => error.name);

const LIMITS = { maxTextureDimension2D: 8192, maxBindGroups: 4, minUniformBufferOffsetAlignment: 256, maxBufferSize: 268435456 };
// A fake native side: one adapter, devices counted.
function native(t, { adapter = 'yes' } = {}) {
  const calls = [], warnings = [];
  let next = 0;
  const live = new Set();
  Object.assign(globalThis, {
    __lingxiaWarn: message => warnings.push(message),
    __lingxiaGpuAdapter: () => adapter === 'yes' ? JSON.stringify({ features: ['core-features-and-limits', 'float32-filterable'], limits: LIMITS, info: { vendor: 'apple', description: 'Fake GPU' } }) : adapter,
    __lingxiaGpuAdapterWhy: () => 'the View renders on the CPU',
    __lingxiaGpuWgslFeatures: () => JSON.stringify(['packed_4x8_integer_dot_product']),
    __lingxiaGpuRequestDevice: request => {
      calls.push(JSON.parse(request));
      const { features, limits } = JSON.parse(request);
      if (features.includes('timestamp-query')) return JSON.stringify({ error: 'TypeError', message: 'no timestamp-query' });
      if (Object.keys(limits).some(key => !(key in LIMITS))) return JSON.stringify({ error: 'OperationError', message: 'unknown limit' });
      if (live.size >= 4) return JSON.stringify({ error: 'OperationError', warn: true, message: 'this page has 4 live GPU devices' });
      live.add(++next);
      return JSON.stringify({ device: next, features, limits: LIMITS, info: { vendor: 'apple' } });
    },
    __lingxiaGpuDestroy: id => live.delete(id),
    __lingxiaGpuTakeLost: () => '',
  });
  setPageTasks(true);
  t.after(() => {
    resetGpuDevices();
    for (const key of Object.keys(globalThis)) if (key.startsWith('__lingxiaGpu') || key === '__lingxiaWarn') delete globalThis[key];
  });
  return { calls, warnings, live };
}

test('the adapter lists features as a setlike, limits as enumerable getters, and its info', async t => {
  native(t);
  const adapter = await done(gpu.requestAdapter({ featureLevel: 'compatibility', powerPreference: 'high-performance' }));
  assert.ok(adapter instanceof interfaces.GPUAdapter);
  const { features, limits, info } = adapter;
  assert.equal(features.has('core-features-and-limits'), true);
  assert.equal(features.has('texture-formats-tier1'), false, 'a name it does not have answers false');
  assert.equal(features.size, 2);
  assert.deepEqual([...features], ['core-features-and-limits', 'float32-filterable']);
  assert.deepEqual([...features.keys()], [...features.values()]);
  assert.deepEqual([...features.entries()][0], ['core-features-and-limits', 'core-features-and-limits']);
  const seen = [];
  features.forEach((value, key, set) => seen.push(value === key && set === features));
  assert.deepEqual(seen, [true, true]);
  assert.equal(features.add, undefined, 'read-only');
  assert.equal(limits.maxTextureDimension2D, 8192);
  assert.equal(Object.keys(limits).length, 0, 'no own properties');
  const enumerated = []; for (const key in limits) enumerated.push(key);
  assert.equal(enumerated.length, 36);
  assert.equal(info.vendor, 'apple');
  assert.equal(info.isFallbackAdapter, false);
  assert.ok(gpu.wgslLanguageFeatures.has('packed_4x8_integer_dot_product'));
  assert.equal(gpu.wgslLanguageFeatures, gpu.wgslLanguageFeatures, '[SameObject]');
  assert.throws(() => new interfaces.GPUAdapter(), TypeError);
});

test('requestAdapter: an unknown featureLevel and forceFallbackAdapter resolve null; a bad enum rejects', async t => {
  native(t);
  assert.equal(await done(gpu.requestAdapter({ featureLevel: 'nope' })), null);
  assert.equal(await done(gpu.requestAdapter({ forceFallbackAdapter: true })), null);
  assert.equal(await name(gpu.requestAdapter({ powerPreference: 'fast' })), 'TypeError');
  assert.equal(await name(gpu.requestAdapter(7)), 'TypeError');
});

test('requestAdapter: on a device that draws in software, the fallback adapter is the one there is', async t => {
  native(t, { adapter: JSON.stringify({ features: [], limits: LIMITS, info: { vendor: '', isFallbackAdapter: true } }) });
  for (const forceFallbackAdapter of [true, false])
    assert.equal((await done(gpu.requestAdapter({ forceFallbackAdapter }))).info.isFallbackAdapter, true);
});

test('requestAdapter resolves null and says why when the View has no GPU', async t => {
  const { warnings } = native(t, { adapter: 'null' });
  assert.equal(await done(gpu.requestAdapter()), null);
  assert.match(warnings[0], /^VIEW_WEBGPU: the View renders on the CPU/);
});

test("requestAdapter waits on the page's timers while the renderer is still opening, with no setTimeout", async t => {
  const { warnings } = native(t);
  const described = globalThis.__lingxiaGpuAdapter;
  let asked = 0;
  // "Not yet" twice, as a phone's renderer answers before its device opens.
  globalThis.__lingxiaGpuAdapter = () => (++asked <= 2 ? '' : described());
  const { setTimeout: timeout } = globalThis;
  delete globalThis.setTimeout;
  t.after(() => { globalThis.setTimeout = timeout; resetTimers(); });
  const answer = gpu.requestAdapter();
  let state = 'pending', value;
  answer.then(v => { state = 'ok'; value = v; }, e => { state = 'error'; value = e; });
  for (let i = 0, shown = 0; i < 50 && state === 'pending'; i++) { runYields(); runTimers(shown += 16); await settle(); }
  assert.equal(state, 'ok', String(value));
  assert.ok(value instanceof interfaces.GPUAdapter);
  assert.equal(asked, 3);
  assert.deepEqual(warnings, []);
});

test('requestDevice converts its descriptor: unknown features and out-of-range limits are TypeErrors', async t => {
  const { calls } = native(t);
  const adapter = await done(gpu.requestAdapter());
  assert.equal(await name(adapter.requestDevice({ requiredFeatures: ['no-such-feature'] })), 'TypeError');
  assert.equal(await name(adapter.requestDevice({ requiredFeatures: 7 })), 'TypeError', 'not a sequence');
  assert.equal(await name(adapter.requestDevice({ requiredLimits: { maxBindGroups: -1 } })), 'TypeError');
  assert.equal(await name(adapter.requestDevice({ requiredLimits: { maxBufferSize: 2 ** 64 } })), 'TypeError');
  assert.equal(await name(adapter.requestDevice({ requiredFeatures: ['timestamp-query'] })), 'TypeError', 'native refused');
  assert.equal(await name(adapter.requestDevice({ requiredLimits: { noSuchLimit: 1 } })), 'OperationError');
  assert.equal(calls.length, 2, 'conversion errors never reach native');
  const device = await done(adapter.requestDevice({ requiredLimits: { maxBindGroups: undefined, maxBufferSize: 1024.9 }, label: 'game' }));
  assert.deepEqual(calls.at(-1).limits, { maxBufferSize: 1024 }, 'undefined is skipped, the rest truncated');
  assert.deepEqual(calls.at(-1).features, ['core-features-and-limits'], 'the core level enables it');
  assert.ok(device instanceof interfaces.GPUDevice);
  assert.equal(device.label, 'game');
  assert.equal(device.queue, device.queue, '[SameObject]');
  assert.equal(await name(adapter.requestDevice()), 'OperationError', 'a consumed adapter opens no second device');
});

test('a compatibility adapter enables only what is asked', async t => {
  const { calls } = native(t);
  const adapter = await done(gpu.requestAdapter({ featureLevel: 'compatibility' }));
  await done(adapter.requestDevice());
  assert.deepEqual(calls.at(-1).features, []);
});

test('requestDevice with no current page rejects InvalidStateError and says where to request it', async t => {
  const { warnings, calls } = native(t);
  const adapter = await done(gpu.requestAdapter());
  setPageTasks(false);
  const request = adapter.requestDevice();
  setPageTasks(true);
  assert.equal(await name(request), 'InvalidStateError');
  assert.equal(calls.length, 0);
  assert.match(warnings[0], /^VIEW_WEBGPU: requestDevice\(\) ran with no current page.*in onContext or a handler/);
  assert.equal(await name(adapter.requestDevice()), 'ok', 'the adapter was not consumed');
});

test('the fifth live device rejects OperationError and warns; a destroyed one frees its place', async t => {
  const { warnings } = native(t);
  const devices = [];
  for (let i = 0; i < 4; i++) devices.push(await done((await done(gpu.requestAdapter())).requestDevice()));
  assert.equal(liveDevices(), 4);
  assert.equal(await name((await done(gpu.requestAdapter())).requestDevice()), 'OperationError');
  assert.match(warnings.at(-1), /^VIEW_WEBGPU: this page has 4 live GPU devices/);
  devices[0].destroy();
  assert.equal((await devices[0].lost).reason, 'destroyed');
  assert.equal(await name((await done(gpu.requestAdapter())).requestDevice()), 'ok');
});

test('lose-device loses every live device as unknown; destroy is idempotent and not a loss', async t => {
  const { live } = native(t);
  const a = await done((await done(gpu.requestAdapter())).requestDevice());
  const b = await done((await done(gpu.requestAdapter())).requestDevice());
  b.destroy(); b.destroy();
  assert.deepEqual(JSON.parse(loseGpu()), { devices: 1, canvases: [] });
  const info = await a.lost;
  assert.ok(info instanceof interfaces.GPUDeviceLostInfo);
  assert.equal(info.reason, 'unknown');
  assert.equal(info.message, 'lxdev page lose-device');
  assert.equal((await b.lost).reason, 'destroyed');
  assert.equal(live.size, 0);
});

test('ids: destroy keeps an id, collection frees it once, an ended owner frees nothing', async () => {
  const ids = new Ids();
  assert.equal(ids.alloc(), 1);
  assert.equal(ids.alloc(), 2);
  ids.release(1);
  assert.equal(ids.alloc(), 1, 'reused');
  assert.equal(ids.live, 2);
  const freed = [];
  const owner = { dead: false, collected(id) { if (!this.dead) freed.push(id); } };
  (() => { for (let i = 0; i < 100; i++) track({ i }, owner, 1000 + i); })();
  let kept = { kept: true };
  track(kept, owner, 7);
  for (let i = 0; i < 20 && freed.length < 100; i++) { gc(); await settle(); }
  assert.equal(freed.length, 100);
  assert.ok(!freed.includes(7), 'a live wrapper keeps its id');
  owner.dead = true;
  kept = null;
  for (let i = 0; i < 5; i++) { gc(); await settle(); }
  assert.equal(freed.length, 100);
});

test('[EnforceRange] and restricted floats throw TypeError; fast paths keep integers', () => {
  assert.equal(u32(5), 5);
  assert.equal(u32(5.9), 5);
  assert.equal(u32('7'), 7);
  assert.throws(() => u32(-1), TypeError);
  assert.throws(() => u32(2 ** 32), TypeError);
  assert.throws(() => u32(NaN), TypeError);
  assert.throws(() => u32(Infinity), TypeError);
  assert.throws(() => u32(1n), TypeError);
  assert.equal(u64(2 ** 40), 2 ** 40);
  assert.equal(u64(2 ** 53 - 1), 2 ** 53 - 1);
  assert.equal(u64(2 ** 60), 2 ** 60, 'WebIDL takes every finite double below 2^64');
  assert.throws(() => u64(2 ** 64), TypeError);
  assert.equal(i32(-5), -5);
  assert.throws(() => i32(2 ** 31), TypeError);
  assert.equal(enforceRange(-0.5, 0, 1, 'x'), 0);
  assert.throws(() => double(NaN), TypeError);
  assert.equal(double('1.5'), 1.5);
  assert.throws(() => float(1e39), TypeError);
  assert.equal(float(3.4e38), 3.4e38);
});
