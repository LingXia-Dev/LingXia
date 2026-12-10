// The WebGPU binding of View pages. Until the canvas ring lands, `navigator.gpu` and the `GPU*`
// globals stay off: dev builds reach the binding through `__lingxiaWebGPUTest`.
import { gpu, GPU, GPUAdapter, GPUAdapterInfo, GPUSupportedLimits } from './gpu.js';
import { GPUDevice, GPUQueue, GPUDeviceLostInfo, loseGpuDevices, resetGpuDevices, liveDevices, pollLost } from './device.js';
import { GPUSupportedFeatures, WGSLLanguageFeatures } from './setlike.js';
import { loseGpuCanvases } from '../gpu-canvas.js';

export { gpu };
export const interfaces = { GPU, GPUAdapter, GPUAdapterInfo, GPUSupportedLimits, GPUSupportedFeatures, WGSLLanguageFeatures, GPUDevice, GPUQueue, GPUDeviceLostInfo };

/**
 * `lxdev page lose-device`: every live device of the page is lost, which ends the contexts
 * configured to them and every pending one; then every remaining context ends as a loss.
 */
export function loseGpu(why = 'lxdev page lose-device') {
  const ended = loseGpuCanvases('the device was lost');
  const devices = loseGpuDevices(why);
  return JSON.stringify({ ended, devices });
}

export { resetGpuDevices, liveDevices, pollLost };

/** The dev-build hook commits 1–3 are driven through. */
export function installTestHook() {
  if (globalThis.__lingxiaGpuTest !== true || globalThis.__lingxiaWebGPUTest) return;
  Object.defineProperty(globalThis, '__lingxiaWebGPUTest', { value: Object.freeze({ gpu, interfaces, liveDevices }), configurable: true });
}
