import { useLocal } from '@lingxia/view';
import { replay, type Trace } from '../../shared/trace';
import threeTriangle from '../../shared/traces/three-triangle.json';

export const config = { title: 'WebGPU crossing bench' };

// The crossing benchmark (phase-1 plan §2.6, bars of D4): each scene's frame runs through the real
// GPU* classes, flushed at its end and decoded natively with no GPU work. Per scene it reports
// encode, crossing and decode, the frame's JS total, µs a call, and the binding's share of the
// frame. A scene is the synthetic 500-draw frame or a recorded call mix (shared/trace.ts); a
// running scene measures itself the same way through `raw.count`.
declare const __lingxiaWebGPUTest: any;
declare function requestAnimationFrame(callback: (time: number) => void): number;

const DRAWS = 500, WARMUP = 60, FRAMES = 600;

type Result = Record<string, number | string>;

function quantile(values: Float64Array, q: number) {
  const sorted = Float64Array.from(values).sort();
  return sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
}
const median = (values: Float64Array) => quantile(values, 0.5);
const round = (ms: number) => Math.round(ms * 1000) / 1000;

/** The synthetic scene: 500 draws × 8 calls, one pass. */
function synthetic(device: GPUDevice, raw: any) {
  const buffer = (size: number, usage: number) => raw.create(device, 'createBuffer', { size, usage });
  const uniforms = buffer(DRAWS * 256, 0x48), vertices = buffer(4096, 0x28), normals = buffer(4096, 0x28), indices = buffer(1024, 0x18);
  const layout = raw.create(device, 'createBindGroupLayout', { entries: [{ binding: 0, visibility: 3, buffer: {} }] });
  const groups = [0, 1].map(() => raw.create(device, 'createBindGroup', { layout, entries: [{ binding: 0, resource: { buffer: uniforms, size: 256 } }] }));
  const module = raw.create(device, 'createShaderModule', { code: '' });
  const pipeline = raw.create(device, 'createRenderPipeline', 0, {
    layout: 'auto',
    vertex: { module, buffers: [
      { arrayStride: 12, attributes: [{ format: 'float32x3', offset: 0, shaderLocation: 0 }] },
      { arrayStride: 12, attributes: [{ format: 'float32x3', offset: 0, shaderLocation: 1 }] },
    ] },
    fragment: { module, targets: [{ format: 'bgra8unorm' }] },
  });
  const view = raw.create(device, 'createView', raw.create(device, 'createTexture', { size: [64, 64], format: 'bgra8unorm', usage: 0x10 }), {});
  const pass = { colorAttachments: [{ view, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } }] };
  const data = new Float32Array(16), list: unknown[] = [null];
  return {
    frame() {
      const encoder = device.createCommandEncoder();
      const p = encoder.beginRenderPass(pass as GPURenderPassDescriptor);
      for (let i = 0; i < DRAWS; i++) {
        p.setPipeline(pipeline);
        p.setBindGroup(0, groups[0]);
        p.setBindGroup(1, groups[1]);
        p.setVertexBuffer(0, vertices);
        p.setVertexBuffer(1, normals);
        p.setIndexBuffer(indices, 'uint16');
        p.drawIndexed(36);
        data[0] = i;
        device.queue.writeBuffer(uniforms, i * 256, data);
      }
      p.end();
      list[0] = encoder.finish();
      device.queue.submit(list as GPUCommandBuffer[]);
    },
  };
}

/**
 * Runs `frame` for WARMUP + FRAMES animation frames and reports the split of D4. Encode is the
 * binding's JS alone: the crossings a frame's submits make inside it count as crossing.
 */
async function measure(name: string, device: GPUDevice, raw: any, frame: () => void, signal: AbortSignal): Promise<Result> {
  const encode = new Float64Array(FRAMES), cross = new Float64Array(FRAMES), decode = new Float64Array(FRAMES), total = new Float64Array(FRAMES), calls = new Float64Array(FRAMES), flushes = new Float64Array(FRAMES);
  let heapStart = { bytes: 0 } as any;
  raw.count(device, true);
  for (let n = 0; n < WARMUP + FRAMES; n++) {
    await new Promise(resolve => requestAnimationFrame(resolve));
    if (signal.aborted) throw Error('the canvas closed');
    if (n === WARMUP) heapStart = raw.heap();
    raw.counters(device);
    const t0 = performance.now();
    frame();
    const t1 = performance.now();
    const inFrame = raw.counters(device);
    raw.flush(device);
    const t2 = performance.now();
    const last = raw.counters(device);
    const at = n - WARMUP;
    if (at < 0) continue;
    encode[at] = t1 - t0 - inFrame.flushMs; cross[at] = inFrame.crossMs + last.crossMs; total[at] = t2 - t0;
    decode[at] = inFrame.decodeMs + last.decodeMs; calls[at] = inFrame.commands + last.commands; flushes[at] = inFrame.flushes + last.flushes;
  }
  raw.count(device, false);
  const heapEnd = raw.heap();
  const encodeMs = median(encode), crossMs = median(cross), totalMs = median(total), perFrame = median(calls);
  return {
    scene: name, engine: heapEnd.engine ?? 'unknown', frames: FRAMES, callsPerFrame: perFrame, flushesPerFrame: median(flushes),
    encodeMedianMs: round(encodeMs), crossMedianMs: round(crossMs), decodeMedianMs: round(median(decode)),
    // A replayed scene has no JS of its own: its frame total is the binding's. A running scene's
    // frame total comes from its own frame callback and gives the share its meaning.
    frameJsMedianMs: round(totalMs), frameJsP95Ms: round(quantile(total, 0.95)),
    bindingMedianMs: round(encodeMs + crossMs), bindingShare: round((encodeMs + crossMs) / totalMs),
    usPerCall: perFrame ? round((encodeMs * 1000) / perFrame) : 0,
    heapSource: heapEnd.source ?? 'none', heapGrowthBytes: heapEnd.bytes - heapStart.bytes,
  };
}

async function bench(signal: AbortSignal, report: (result: Result) => void) {
  const hook = __lingxiaWebGPUTest, raw = hook.raw;
  const adapter = await hook.gpu.requestAdapter();
  if (!adapter) throw Error('no WebGPU adapter on this device');
  const device: GPUDevice = await adapter.requestDevice();
  // Decode-only: the frame's commands cross and decode, and run nothing on the GPU.
  raw.decodeOnly(device, true);
  const view = raw.create(device, 'createView', raw.create(device, 'createTexture', { size: [64, 64], format: 'bgra8unorm', usage: 0x10 }), {});
  const scenes: [string, { frame(): void }][] = [
    ['synthetic-500', synthetic(device, raw)],
    ...[threeTriangle as Trace].map(trace => [`replay:${trace.name}`, replay(device, raw, trace, view)] as [string, { frame(): void }]),
  ];
  raw.flush(device);
  for (const [name, scene] of scenes) report(await measure(name, device, raw, () => scene.frame(), signal));
  device.destroy();
}

export function render() {
  const results = useLocal<Result[]>([]);
  const failure = useLocal('');
  const done = useLocal(false);
  return (
    <page className="p-6 gap-3">
      <text className="text-xl font-bold">WebGPU crossing bench</text>
      <text className="text-muted">{`Per scene: encode, crossing and decode, the frame's JS total and µs a call, ${FRAMES} frames after ${WARMUP} warm-up.`}</text>
      <canvas context="webgpu" aria-label="Bench" className="h-[8px]"
        onContext={event => {
          bench(event.signal, answer => {
            console.log(`VIEW_WEBGPU_BENCH ${JSON.stringify(answer)}`);
            results.set([...results.value, answer]);
          }).then(() => done.set(true), error => {
            console.log(`VIEW_WEBGPU_BENCH ${JSON.stringify({ error: String(error?.message ?? error) })}`);
            failure.set(String(error?.message ?? error));
          });
        }} />
      {!done.value && !failure.value ? <text data-testid="status">Running…</text> : null}
      {failure.value ? <text data-testid="status">{`Failed: ${failure.value}`}</text> : null}
      {results.value.map(result => <text key={result.scene} data-testid={String(result.scene)}>{JSON.stringify(result)}</text>)}
      {done.value ? <text data-testid="status">Done</text> : null}
    </page>
  );
}
