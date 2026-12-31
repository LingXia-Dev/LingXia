// `navigator.gpu`: the page side of the adapter the View renderer chose for this process.
import { INTERNAL, GPUSupportedFeatures, WGSLLanguageFeatures } from './setlike.js';
import { GPU_FEATURE_NAMES, POWER_PREFERENCES, bool, dictionary, enumValue, operationError, promising, record, sequence, string, u64, usv } from './idl.js';
import { openDevice } from './device.js';
import { scheduler } from '../task.js';
import { hostWait } from '../host-wait.js';

import { native } from './native.js';
const warn = message => globalThis.__lingxiaWarn?.(`VIEW_WEBGPU: ${message}`);
// A host promise resolves as a task of its page.
const nextTask = () => scheduler.yield();

// How long `requestAdapter` waits for the renderer to open its device and publish the adapter.
const ADAPTER_WAIT_MS = 3000, ADAPTER_POLL_MS = 16;

/** Every limit of `GPUSupportedLimits`, in the spec's order. */
export const LIMIT_NAMES = Object.freeze([
  'maxTextureDimension1D', 'maxTextureDimension2D', 'maxTextureDimension3D', 'maxTextureArrayLayers', 'maxBindGroups',
  'maxBindGroupsPlusVertexBuffers', 'maxImmediateSize', 'maxBindingsPerBindGroup', 'maxDynamicUniformBuffersPerPipelineLayout',
  'maxDynamicStorageBuffersPerPipelineLayout', 'maxSampledTexturesPerShaderStage', 'maxSamplersPerShaderStage',
  'maxStorageBuffersPerShaderStage', 'maxStorageBuffersInVertexStage', 'maxStorageBuffersInFragmentStage',
  'maxStorageTexturesPerShaderStage', 'maxStorageTexturesInVertexStage', 'maxStorageTexturesInFragmentStage',
  'maxUniformBuffersPerShaderStage', 'maxUniformBufferBindingSize', 'maxStorageBufferBindingSize',
  'minUniformBufferOffsetAlignment', 'minStorageBufferOffsetAlignment', 'maxVertexBuffers', 'maxBufferSize',
  'maxVertexAttributes', 'maxVertexBufferArrayStride', 'maxInterStageShaderVariables', 'maxColorAttachments',
  'maxColorAttachmentBytesPerSample', 'maxComputeWorkgroupStorageSize', 'maxComputeInvocationsPerWorkgroup',
  'maxComputeWorkgroupSizeX', 'maxComputeWorkgroupSizeY', 'maxComputeWorkgroupSizeZ', 'maxComputeWorkgroupsPerDimension',
]);

const limitValues = new WeakMap();
/** `GPUSupportedLimits`: enumerable getters on the prototype, as WebIDL attributes are. */
export class GPUSupportedLimits {
  constructor(token, values) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    limitValues.set(this, Object.freeze({ ...values }));
  }
}
for (const name of LIMIT_NAMES) {
  Object.defineProperty(GPUSupportedLimits.prototype, name, {
    enumerable: true, configurable: true,
    get() { return limitValues.get(this)?.[name] ?? 0; },
  });
}

const infoValues = new WeakMap();
export class GPUAdapterInfo {
  constructor(token, info) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    infoValues.set(this, Object.freeze({ vendor: '', architecture: '', device: '', description: '', subgroupMinSize: 0, subgroupMaxSize: 0, isFallbackAdapter: false, ...info }));
  }
}
for (const name of ['vendor', 'architecture', 'device', 'description', 'subgroupMinSize', 'subgroupMaxSize', 'isFallbackAdapter']) {
  Object.defineProperty(GPUAdapterInfo.prototype, name, { enumerable: true, configurable: true, get() { return infoValues.get(this)?.[name]; } });
}

export class GPUAdapter {
  #features; #limits; #info; #consumed = false; #featureLevel;
  constructor(token, described, featureLevel) {
    if (token !== INTERNAL) throw TypeError('Illegal constructor');
    this.#features = new GPUSupportedFeatures(INTERNAL, described.features);
    this.#limits = new GPUSupportedLimits(INTERNAL, described.limits);
    this.#info = new GPUAdapterInfo(INTERNAL, described.info);
    this.#featureLevel = featureLevel;
  }
  get features() { return this.#features; }
  get limits() { return this.#limits; }
  get info() { return this.#info; }

  requestDevice(descriptor) {
    return promising(() => {
      const desc = dictionary(descriptor, 'GPUAdapter.requestDevice');
      const label = desc.label === undefined ? '' : usv(desc.label, 'GPUDeviceDescriptor.label');
      const features = desc.requiredFeatures === undefined ? []
        : sequence(desc.requiredFeatures, (value, what) => enumValue(value, GPU_FEATURE_NAMES, what), 'GPUDeviceDescriptor.requiredFeatures');
      const limits = desc.requiredLimits === undefined ? []
        : record(desc.requiredLimits, (value, what) => value === undefined ? undefined : u64(value, what), 'GPUDeviceDescriptor.requiredLimits');
      const queue = dictionary(desc.defaultQueue, 'GPUDeviceDescriptor.defaultQueue');
      const queueLabel = queue.label === undefined ? '' : usv(queue.label, 'GPUQueueDescriptor.label');
      // A consumed adapter opens no second device (L2955; CTS requestDevice:stale).
      if (this.#consumed) throw operationError('this GPUAdapter already opened a device: request a new adapter');
      // The core level enables core-features-and-limits without asking (spec: requestDevice).
      if (this.#featureLevel === 'core' && this.#features.has('core-features-and-limits') && !features.includes('core-features-and-limits'))
        features.push('core-features-and-limits');
      // Throws when refused, which leaves the adapter unconsumed (CTS requestDevice:stale).
      const opened = openDevice({ features, limits: limits.filter(([, value]) => value !== undefined), label, queueLabel });
      this.#consumed = true;
      return opened;
    });
  }
}

export class GPU {
  #wgsl = null;
  constructor(token) { if (token !== INTERNAL) throw TypeError('Illegal constructor'); }

  requestAdapter(options) {
    return promising(() => {
      const opts = dictionary(options, 'GPU.requestAdapter');
      const featureLevel = opts.featureLevel === undefined ? 'core' : string(opts.featureLevel, 'GPURequestAdapterOptions.featureLevel');
      if (opts.powerPreference !== undefined) enumValue(opts.powerPreference, POWER_PREFERENCES, 'GPURequestAdapterOptions.powerPreference');
      const fallback = bool(opts.forceFallbackAdapter);
      bool(opts.xrCompatible);
      return adapterFor(featureLevel, fallback);
    });
  }

  getPreferredCanvasFormat() {
    return native('PreferredFormat')?.() || 'bgra8unorm';
  }

  get wgslLanguageFeatures() {
    this.#wgsl ??= new WGSLLanguageFeatures(INTERNAL, JSON.parse(native('WgslFeatures')?.() || '[]'));
    return this.#wgsl;
  }
}

// A runtime wait: never throttled, so an adapter still opening is found on a hidden page too.
const after = ms => new Promise(resolve => hostWait(ms, 'requestAdapter', resolve));

async function adapterFor(featureLevel, fallback) {
  try {
    return await waitForAdapter(featureLevel, fallback);
  } catch (error) {
    // A fault of the binding itself is never left to a page that swallows the rejection.
    warn(`requestAdapter failed inside the View: ${error?.message ?? error}`);
    throw error;
  }
}

async function waitForAdapter(featureLevel, fallback) {
  await nextTask();
  // Any other feature level resolves null (L2527; CTS requestAdapter_invalid_featureLevel).
  if (featureLevel !== 'core' && featureLevel !== 'compatibility') return null;
  const started = Date.now();
  for (;;) {
    const answer = native('Adapter')?.();
    if (answer === undefined || answer === 'null') {
      warn(answer === undefined
        ? 'requestAdapter() resolved null: this app was built without the GPU renderer (`<platform>.gpu` in lingxia.yaml)'
        : native('AdapterWhy')?.() || 'this device has no WebGPU adapter: the View renders on the CPU');
      return null;
    }
    if (answer) {
      const described = JSON.parse(answer);
      // The one adapter is the renderer's: a software one only where the device has no other.
      if (fallback && !described.info.isFallbackAdapter) return null;
      globalThis.__lingxiaGpuTrace?.('requestAdapter: an adapter');
      return new GPUAdapter(INTERNAL, described, featureLevel);
    }
    if (Date.now() - started > ADAPTER_WAIT_MS) {
      warn('the GPU renderer did not open within 3 s, so requestAdapter() resolved null');
      return null;
    }
    await after(ADAPTER_POLL_MS);
  }
}

export const gpu = new GPU(INTERNAL);
