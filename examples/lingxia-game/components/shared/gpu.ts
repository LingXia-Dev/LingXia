import { useLocal, useRef } from '@lingxia/view';

import { hasAdapter } from './gpu-probe';

export { gpuMissing, hasAdapter } from './gpu-probe';

/**
 * True once this device turns out to have no WebGPU: asked once when the page first renders, and set by
 * the page when its game fails to open for want of a device.
 */
export function useNoGpu() {
  const missing = useLocal(false);
  const asked = useRef(false);
  if (!asked.current) {
    asked.current = true;
    void hasAdapter().then(ok => { if (!ok) missing.set(true); });
  }
  return missing;
}
