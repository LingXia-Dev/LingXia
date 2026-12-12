import { useLocal, useRef } from '@lingxia/view';

// Whether this device can run the games at all: WebGPU needs Metal or Vulkan, so older devices
// answer `requestAdapter()` with null, or cannot create a device from the adapter.

/** Resolves false where `navigator.gpu` gives no adapter. */
export async function hasAdapter(): Promise<boolean> {
  try {
    return (await navigator.gpu?.requestAdapter()) != null;
  } catch {
    return false;
  }
}

/** After a game failed to open: true when the device itself is the reason, so a "needs a newer device" screen is right. */
export async function gpuMissing(): Promise<boolean> {
  try {
    const adapter = await navigator.gpu?.requestAdapter();
    if (!adapter) return true;
    (await adapter.requestDevice()).destroy();
    return false;
  } catch {
    return true;
  }
}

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
