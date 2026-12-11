// The WebGPU binding of View pages. Until the canvas ring lands, `navigator.gpu` and the `GPU*`
// globals stay off: dev builds reach the binding through `__lingxiaWebGPUTest`.
import { gpu, GPU, GPUAdapter, GPUAdapterInfo, GPUSupportedLimits } from './gpu.js';
import { GPUDevice, GPUQueue, GPUDeviceLostInfo, loseGpuDevices, resetGpuDevices, liveDevices, pollLost, gpuTaskEnd, stateOf } from './device.js';
import { objectInterfaces, rawCreate, flush, pollNow } from './objects.js';
import { errorInterfaces } from './errors.js';
import { GPUSupportedFeatures, WGSLLanguageFeatures } from './setlike.js';
import { loseGpuCanvases } from '../gpu-canvas.js';

export { gpu };
export const interfaces = { GPU, GPUAdapter, GPUAdapterInfo, GPUSupportedLimits, GPUSupportedFeatures, WGSLLanguageFeatures, GPUDevice, GPUQueue, GPUDeviceLostInfo, ...objectInterfaces, ...errorInterfaces };
/**
 * `lxdev page lose-device`: every live device of the page is lost, which ends the contexts
 * configured to them and every pending one; then every remaining context ends as a loss.
 */
export function loseGpu(why = 'lxdev page lose-device') {
  const ended = loseGpuCanvases('the device was lost');
  const devices = loseGpuDevices(why);
  return JSON.stringify({ ended, devices });
}

export { resetGpuDevices, liveDevices, pollLost, gpuTaskEnd };

/**
 * What tests and the bench drive the binding through until `navigator.gpu` lands: setup objects
 * made by their raw create op, and a device's stream sent at once.
 */
export const raw = Object.freeze({
  create: (device, name, ...args) => rawCreate(stateOf(device), name, ...args),
  flush: device => flush(stateOf(device)),
  stream: device => stateOf(device).stream,
  id: device => stateOf(device).id,
  /** Polls natively and delivers what settled, as the 4 ms timer would. */
  poll: pollNow,
  /** The bench's mode: the device's flushes decode and run nothing. */
  decodeOnly: (device, on) => globalThis.__lingxiaGpuDecodeOnly?.(stateOf(device).id, on !== false),
  /** How long native took to decode the device's last flush, in ns. */
  decodeNanos: () => globalThis.__lingxiaGpuDecodeNanos?.() ?? 0,
  /** `{ engine, source, bytes }`: the heap after a collection, where the engine has a figure. */
  heap: () => JSON.parse(globalThis.__lingxiaGpuHeap?.() ?? '{"bytes":0}'),
});

/** The dev-build hook commits 1–3 are driven through. */
export function installTestHook() {
  if (globalThis.__lingxiaGpuTest !== true || globalThis.__lingxiaWebGPUTest) return;
  Object.defineProperty(globalThis, '__lingxiaWebGPUTest', { value: Object.freeze({ gpu, interfaces, liveDevices, raw }), configurable: true });
}
