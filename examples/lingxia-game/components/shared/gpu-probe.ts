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

/**
 * After a game failed to open: true when the platform has no WebGPU adapter, or its adapter opens
 * no device (`requestDevice()` rejects OperationError), so a "needs a newer device" screen is
 * right. Engines can hide that rejection (three falls back to WebGL), so a default device is
 * asked for again. Any other failure is the game's own and should surface.
 */
export async function gpuMissing(): Promise<boolean> {
  const adapter = await navigator.gpu?.requestAdapter().catch(() => null);
  if (!adapter) return true;
  try {
    (await adapter.requestDevice()).destroy();
    return false;
  } catch (error) {
    return (error as { name?: unknown } | null)?.name === 'OperationError';
  }
}
