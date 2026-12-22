import assert from 'node:assert/strict';
import { afterEach, test } from 'node:test';
import { gpuMissing, hasAdapter } from '../../components/shared/gpu-probe.ts';

// What the View WebGPU runtime answers on a device without WebGPU: `requestAdapter()` null, or an
// adapter whose `requestDevice()` rejects with OperationError.
function refused(name: string) {
  return Object.assign(new Error(`${name}: refused`), { name });
}

let destroyed = 0;
function platform(gpu: unknown) {
  Object.defineProperty(globalThis, 'navigator', { value: { gpu }, configurable: true });
}
function adapter(requestDevice: () => Promise<unknown>) {
  return { requestAdapter: async () => ({ requestDevice }) };
}
const device = async () => ({ destroy: () => { destroyed++; } });

afterEach(() => {
  destroyed = 0;
  platform(undefined);
});

test('no navigator.gpu means the GPU is missing', async () => {
  platform(undefined);
  assert.equal(await hasAdapter(), false);
  assert.equal(await gpuMissing(), true);
});

test('a null adapter means the GPU is missing', async () => {
  platform({ requestAdapter: async () => null });
  assert.equal(await hasAdapter(), false);
  assert.equal(await gpuMissing(), true);
});

test('a rejected adapter request means the GPU is missing', async () => {
  platform({ requestAdapter: async () => { throw refused('OperationError'); } });
  assert.equal(await hasAdapter(), false);
  assert.equal(await gpuMissing(), true);
});

test('an adapter that opens no device means the GPU is missing', async () => {
  // The regression: an adapter alone once counted as a working GPU, so a game whose engine
  // hid the device refusal (three falls back to WebGL) ended failed instead of showing NeedsGpu.
  platform(adapter(async () => { throw refused('OperationError'); }));
  assert.equal(await hasAdapter(), true);
  assert.equal(await gpuMissing(), true);
});

test('any other device failure is the game’s own', async () => {
  platform(adapter(async () => { throw refused('TypeError'); }));
  assert.equal(await gpuMissing(), false);
});

test('a working device is not missing, and the probe gives its device back', async () => {
  platform(adapter(device));
  assert.equal(await gpuMissing(), false);
  assert.equal(destroyed, 1);
});
