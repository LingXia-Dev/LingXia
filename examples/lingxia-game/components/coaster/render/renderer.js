// WebGPU (a View page has no WebGL), neutral tone mapping so the red track stays red, and a pixel budget
// so large windows hold 60 fps.
import * as THREE from 'three/webgpu';
import { QUALITY } from '../core/gpu.js';
import { debug } from '../core/debug.js';

export async function createRenderer({ canvas, trackTimestamp = false } = {}) {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false, powerPreference: 'high-performance', trackTimestamp });
  await renderer.init();
  // Three r187 can reuse a ShadowMaterial stage after releasing its GPU module
  // between the warm-up and the first culled frame. The stage still has its WGSL.
  const backend = renderer.backend;
  const createPipeline = backend.createRenderPipeline;
  backend.createRenderPipeline = function (object, promises) {
    const { vertexProgram, fragmentProgram } = object.pipeline;
    if (!this.get(vertexProgram).module) this.createProgram(vertexProgram);
    if (!this.get(fragmentProgram).module) this.createProgram(fragmentProgram);
    return createPipeline.call(this, object, promises);
  };
  const info = backend.device?.adapterInfo;
  debug(`[gpu] WebGPU ${info?.vendor ?? ''} ${info?.architecture ?? ''} ${info?.description ?? ''}`.trim());
  renderer.toneMapping = THREE.NeutralToneMapping;
  renderer.toneMappingExposure = 1;
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  return renderer;
}

export function pixelRatioFor(width, height, scale = 1) {
  const wanted = Math.min(scale, QUALITY.maxDpr);
  const budget = Math.sqrt(QUALITY.pixels / Math.max(1, width * height));
  return Math.max(1, Math.min(wanted, budget));
}
