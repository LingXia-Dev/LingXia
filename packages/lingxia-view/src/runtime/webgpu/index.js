// The WebGPU binding of View pages: `navigator.gpu`, the `GPU*` interfaces and flag namespaces as
// globals, where the native side has WebGPU.
import { gpu, GPU, GPUAdapter, GPUAdapterInfo, GPUSupportedLimits } from './gpu.js';
import { GPUDevice, GPUQueue, GPUDeviceLostInfo, loseGpuDevices, loseGpuDevice, resetGpuDevices, liveDevices, pollLost, gpuTaskEnd, stateOf } from './device.js';
import { objectInterfaces, rawCreate, flush, pollNow, gpuWake } from './objects.js';
import { errorInterfaces } from './errors.js';
import { GPUSupportedFeatures, WGSLLanguageFeatures } from './setlike.js';
import { loseGpuCanvases, lostCanvases, gpuCanvasDevice, endGpuCanvas } from '../gpu-canvas.js';
import { GPUCanvasContext } from './canvas.js';

export { gpu };
export const interfaces = { GPU, GPUAdapter, GPUAdapterInfo, GPUSupportedLimits, GPUSupportedFeatures, WGSLLanguageFeatures, GPUDevice, GPUQueue, GPUDeviceLostInfo, GPUCanvasContext, ...objectInterfaces, ...errorInterfaces };
// Engines read `error.constructor.name` (three tells GPUOutOfMemoryError so), and release builds
// minify: every interface keeps its WebIDL name.
for (const [name, Class] of Object.entries(interfaces)) Object.defineProperty(Class, 'name', { value: name, configurable: true });

const flags = entries => Object.freeze(Object.setPrototypeOf(entries, null));
/** The flag namespaces (spec §3.x): plain constants, as globals. */
export const namespaces = Object.freeze({
  GPUBufferUsage: flags({ MAP_READ: 0x1, MAP_WRITE: 0x2, COPY_SRC: 0x4, COPY_DST: 0x8, INDEX: 0x10, VERTEX: 0x20, UNIFORM: 0x40, STORAGE: 0x80, INDIRECT: 0x100, QUERY_RESOLVE: 0x200 }),
  GPUTextureUsage: flags({ COPY_SRC: 0x1, COPY_DST: 0x2, TEXTURE_BINDING: 0x4, STORAGE_BINDING: 0x8, RENDER_ATTACHMENT: 0x10, TRANSIENT_ATTACHMENT: 0x20 }),
  GPUShaderStage: flags({ VERTEX: 0x1, FRAGMENT: 0x2, COMPUTE: 0x4 }),
  GPUMapMode: flags({ READ: 0x1, WRITE: 0x2 }),
  GPUColorWrite: flags({ RED: 0x1, GREEN: 0x2, BLUE: 0x4, ALPHA: 0x8, ALL: 0xf }),
});

/** Whether this process has WebGPU: the native binding is installed (the `gpu` feature). */
export const hasWebGPU = () => typeof globalThis.__lingxiaGpuAdapter === 'function';

/** The globals a page sees, where it has WebGPU; none where it has not, so engines fall back. */
export function exposeWebGPU() {
  if (!hasWebGPU()) return;
  for (const [name, value] of Object.entries({ ...interfaces, ...namespaces })) {
    if (!(name in globalThis)) Object.defineProperty(globalThis, name, { value, writable: true, configurable: true });
  }
}

/**
 * `lxdev page lose-device`: every live device of the page is lost and every context ends as a
 * loss. With `canvas`, only the device that canvas draws with is lost, which ends every canvas
 * on it (and, as any device loss does, every pending one). Answers the devices lost and the
 * labels of the canvases that ended.
 */
export function loseGpu(why = 'lxdev page lose-device', canvas = null) {
  if (canvas !== null && gpuCanvasDevice(canvas) === undefined) return JSON.stringify({ error: 'E_INVALID_ARG: loseDevice takes a <canvas context="webgpu"> on the page' });
  const { result: devices, canvases } = lostCanvases(() => {
    if (canvas === null) {
      loseGpuCanvases('the device was lost');
      return loseGpuDevices(why);
    }
    const device = gpuCanvasDevice(canvas);
    const lost = device ? +loseGpuDevice(device, why) : 0;
    endGpuCanvas(canvas, 'the device was lost');
    return lost;
  });
  return JSON.stringify({ devices, canvases });
}

export { resetGpuDevices, liveDevices, pollLost, gpuTaskEnd, gpuWake };

/**
 * What tests and the bench drive the binding through: setup objects made by their raw create op,
 * and a device's stream sent at once.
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
  /**
   * The bench's counters for `device`, from now on: commands, words and flushes that crossed, and
   * the milliseconds the crossings, native decodes and whole flushes (counting included) took. `counters(device)` reads and resets.
   */
  count: (device, on = true) => { stateOf(device).counters = on ? { commands: 0, words: 0, flushes: 0, crossMs: 0, decodeMs: 0, flushMs: 0 } : null; },
  counters: device => {
    const state = stateOf(device), read = state.counters;
    if (read) state.counters = { commands: 0, words: 0, flushes: 0, crossMs: 0, decodeMs: 0, flushMs: 0 };
    return read;
  },
  /** How long native took to decode the device's last flush, in ns. */
  decodeNanos: () => globalThis.__lingxiaGpuDecodeNanos?.() ?? 0,
  /** `{ engine, source, bytes }`: the heap after a collection, where the engine has a figure. */
  heap: () => JSON.parse(globalThis.__lingxiaGpuHeap?.() ?? '{"bytes":0}'),
});

/** The dev-build hook tests drive the binding through. */
export function installTestHook() {
  if (globalThis.__lingxiaGpuTest !== true || globalThis.__lingxiaWebGPUTest) return;
  Object.defineProperty(globalThis, '__lingxiaWebGPUTest', { value: Object.freeze({ gpu, interfaces, liveDevices, raw }), configurable: true });
}
