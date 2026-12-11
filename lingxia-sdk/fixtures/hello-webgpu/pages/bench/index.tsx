import { useLocal } from '@lingxia/view';

export const config = { title: 'WebGPU crossing bench' };

// The crossing benchmark (phase-1 plan §2.6): 500 draws of 8 calls a frame through the real GPU*
// classes, flushed at submit and decoded natively with no GPU work. Until navigator.gpu lands it
// reaches the binding through the dev builds' hook.
declare const __lingxiaWebGPUTest: any;
declare function requestAnimationFrame(callback: (time: number) => void): number;

const DRAWS = 500, WARMUP = 60, FRAMES = 600;

type Result = Record<string, number | string>;

const median = (values: Float64Array) => quantile(values, 0.5);
function quantile(values: Float64Array, q: number) {
  const sorted = Float64Array.from(values).sort();
  return sorted[Math.min(sorted.length - 1, Math.floor(q * sorted.length))];
}
const round = (ms: number) => Math.round(ms * 1000) / 1000;

async function bench(signal: AbortSignal): Promise<Result> {
  const hook = __lingxiaWebGPUTest, raw = hook.raw;
  const adapter = await hook.gpu.requestAdapter();
  if (!adapter) throw Error('no WebGPU adapter on this device');
  const device = await adapter.requestDevice();
  // Decode-only: the frame's commands cross and decode, and run nothing on the GPU.
  raw.decodeOnly(device, true);
  // Setup through the raw create ops: the bench times only the frame.
  const buffer = (size: number, usage: number) => raw.create(device, 'createBuffer', { size, usage });
  const uniforms = buffer(DRAWS * 256, 0x48), vertices = buffer(4096, 0x28), normals = buffer(4096, 0x28), indices = buffer(1024, 0x18);
  const layout = raw.create(device, 'createBindGroupLayout', { entries: [{ binding: 0, visibility: 3, buffer: {} }] });
  const groups = [0, 1].map(() => raw.create(device, 'createBindGroup', { layout, entries: [{ binding: 0, resource: { buffer: uniforms, size: 256 } }] }));
  const module = raw.create(device, 'createShaderModule', { code: '@vertex fn v(@location(0) p: vec3f, @location(1) n: vec3f) -> @builtin(position) vec4f { return vec4f(p + n * 0.0, 1.0); }\n@fragment fn f() -> @location(0) vec4f { return vec4f(1.0); }' });
  const pipeline = raw.create(device, 'createRenderPipeline', 0, {
    layout: 'auto',
    vertex: { module, buffers: [
      { arrayStride: 12, attributes: [{ format: 'float32x3', offset: 0, shaderLocation: 0 }] },
      { arrayStride: 12, attributes: [{ format: 'float32x3', offset: 0, shaderLocation: 1 }] },
    ] },
    fragment: { module, targets: [{ format: 'bgra8unorm' }] },
  });
  const target = raw.create(device, 'createTexture', { size: [64, 64], format: 'bgra8unorm', usage: 0x10 });
  const view = raw.create(device, 'createView', target, {});
  raw.flush(device);
  const attachment = { view, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0, g: 0, b: 0, a: 1 } };
  const pass = { colorAttachments: [attachment] };
  const data = new Float32Array(16), list: unknown[] = [null];
  // Preallocated, so the measurements retain nothing per frame.
  const encode = new Float64Array(FRAMES), cross = new Float64Array(FRAMES), total = new Float64Array(FRAMES), decode = new Float64Array(FRAMES);
  let heapStart = { bytes: 0 } as any;

  const frame = (at: number) => {
    const t0 = performance.now();
    const encoder = device.createCommandEncoder();
    const p = encoder.beginRenderPass(pass);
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
    const t1 = performance.now();
    device.queue.submit(list);
    const t2 = performance.now();
    if (at < 0) return;
    encode[at] = t1 - t0; cross[at] = t2 - t1; total[at] = t2 - t0; decode[at] = raw.decodeNanos() / 1e6;
  };

  for (let n = 0; n < WARMUP + FRAMES; n++) {
    await new Promise(resolve => requestAnimationFrame(resolve));
    if (signal.aborted) throw Error('the canvas closed');
    if (n === WARMUP) heapStart = raw.heap();
    frame(n - WARMUP);
  }
  const heapEnd = raw.heap();
  device.destroy();
  return {
    engine: heapEnd.engine ?? 'unknown', draws: DRAWS, frames: FRAMES,
    medianMs: round(median(total)), p95Ms: round(quantile(total, 0.95)),
    encodeMedianMs: round(median(encode)), crossMedianMs: round(median(cross)), decodeMedianMs: round(median(decode)),
    heapSource: heapEnd.source ?? 'none', heapGrowthBytes: heapEnd.bytes - heapStart.bytes,
    pass: median(total) <= 1 && quantile(total, 0.95) <= 2 ? 'yes' : 'no',
  };
}

export function render() {
  const result = useLocal<Result | null>(null);
  const failure = useLocal('');
  return (
    <page className="p-6 gap-3">
      <text className="text-xl font-bold">WebGPU crossing bench</text>
      <text className="text-muted">{`${DRAWS} draws × 8 calls, ${FRAMES} frames after ${WARMUP} warm-up; bar: median ≤ 1 ms, p95 ≤ 2 ms, no heap growth.`}</text>
      <canvas context="webgpu" aria-label="Bench" className="h-[8px]"
        onContext={event => {
          bench(event.signal).then(answer => {
            console.log(`VIEW_WEBGPU_BENCH ${JSON.stringify(answer)}`);
            result.set(answer);
          }, error => {
            console.log(`VIEW_WEBGPU_BENCH ${JSON.stringify({ error: String(error?.message ?? error) })}`);
            failure.set(String(error?.message ?? error));
          });
        }} />
      {result.value === null && !failure.value ? <text data-testid="status">Running…</text> : null}
      {failure.value ? <text data-testid="status">{`Failed: ${failure.value}`}</text> : null}
      {result.value ? Object.entries(result.value).map(([key, value]) => <text key={key} data-testid={key}>{`${key}: ${value}`}</text>) : null}
    </page>
  );
}
