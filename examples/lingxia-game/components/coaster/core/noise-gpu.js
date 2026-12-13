// The load-time noise volumes as compute passes: on a phone whose JS engine runs without a JIT the
// same loops take seconds in JS. Each answers the bytes its JS twin in textures.js makes.

const READ = 1; // GPUMapMode.READ
const RNG_STEP = 0x6d2b79f5;

/** Runs `wgsl`'s `main` over `groups` with `buffers` bound in order; answers the last buffer's bytes. */
async function run(device, wgsl, groups, buffers, passes = 1) {
  const module = device.createShaderModule({ code: wgsl });
  const layout = device.createBindGroupLayout({
    entries: buffers.map((b, binding) => ({
      binding, visibility: 4, // GPUShaderStage.COMPUTE
      buffer: { type: b.read ? 'read-only-storage' : 'storage' },
    })),
  });
  const pipelineLayout = device.createPipelineLayout({ bindGroupLayouts: [layout] });
  const made = buffers.map((b) => {
    const buffer = device.createBuffer({ size: b.size, usage: 0x80 | 0x08 | 0x04 }); // STORAGE | COPY_DST | COPY_SRC
    if (b.data) device.queue.writeBuffer(buffer, 0, b.data);
    return buffer;
  });
  const group = device.createBindGroup({ layout, entries: made.map((buffer, binding) => ({ binding, resource: { buffer } })) });
  const out = made[made.length - 1];
  const staging = device.createBuffer({ size: out.size, usage: READ | 0x08 }); // MAP_READ | COPY_DST
  const encoder = device.createCommandEncoder();
  for (let p = 0; p < passes; p++) {
    const pipeline = device.createComputePipeline({ layout: pipelineLayout, compute: { module, entryPoint: `pass${p}` } });
    const pass = encoder.beginComputePass();
    pass.setPipeline(pipeline);
    pass.setBindGroup(0, group);
    pass.dispatchWorkgroups(...groups[p]);
    pass.end();
  }
  encoder.copyBufferToBuffer(out, 0, staging, 0, out.size);
  device.queue.submit([encoder.finish()]);
  await staging.mapAsync(READ);
  const bytes = new Uint8Array(staging.getMappedRange().slice(0));
  staging.unmap();
  for (const b of [...made, staging]) b.destroy();
  return bytes;
}

/** The cloud volume: three octaves of tiling cellular noise, packed as textures.js packs them. */
export async function cloudVolumeOnGpu(device, size, octaves) {
  // Feature points come from the same sequential generator as the JS twin; they are few.
  const offsets = [];
  const parts = octaves.map(([cells, seed]) => {
    let state = seed;
    const points = new Float32Array(cells * cells * cells * 3);
    for (let i = 0; i < points.length; i++) points[i] = ((state = (state * 16807) % 2147483647) - 1) / 2147483646;
    return points;
  });
  let at = 0;
  for (const p of parts) { offsets.push(at); at += p.length; }
  const points = new Float32Array(at);
  parts.forEach((p, i) => points.set(p, offsets[i]));
  const [[c0], [c1], [c2]] = octaves;
  const wgsl = /* wgsl */`
    @group(0) @binding(0) var<storage, read> points: array<f32>;
    @group(0) @binding(1) var<storage, read_write> texels: array<u32>;
    const SIZE = ${size}u;
    fn worley(p: vec3f, cells: i32, offset: u32) -> f32 {
      let q = p * f32(cells);
      let c = vec3i(floor(q));
      var best = 9.0;
      for (var dz = -1; dz <= 1; dz++) {
        for (var dy = -1; dy <= 1; dy++) {
          for (var dx = -1; dx <= 1; dx++) {
            let n = c + vec3i(dx, dy, dz);
            let w = (n + vec3i(cells)) % vec3i(cells);
            let k = offset + u32((w.x + (w.y + w.z * cells) * cells) * 3);
            let e = vec3f(n) + vec3f(points[k], points[k + 1u], points[k + 2u]) - q;
            best = min(best, dot(e, e));
          }
        }
      }
      return max(0.0, 1.0 - sqrt(best));
    }
    fn byte(v: f32) -> u32 { return u32(clamp(round(v * 255.0 * 1.35), 0.0, 255.0)); }
    @compute @workgroup_size(4, 4, 4) fn pass0(@builtin(global_invocation_id) id: vec3u) {
      if (any(id >= vec3u(SIZE))) { return; }
      let p = vec3f(id) / f32(SIZE);
      let low = worley(p, ${c0}, ${offsets[0]}u);
      let mid = worley(p, ${c1}, ${offsets[1]}u);
      let high = worley(p, ${c2}, ${offsets[2]}u);
      texels[(id.z * SIZE + id.y) * SIZE + id.x] = byte(low * 0.62 + mid * 0.26 + high * 0.12)
        | (byte(mid * 0.66 + high * 0.34) << 8u) | (byte(high) << 16u) | (255u << 24u);
    }`;
  const groups = Math.ceil(size / 4);
  return run(device, wgsl, [[groups, groups, groups]], [
    { size: points.byteLength, data: points, read: true },
    { size: size * size * size * 4 },
  ]);
}

/**
 * The ground's tiling value noise: `channels` is, per channel, `[period, seed, amplitude]` layers.
 * The lattice is the JS twin's generator in closed form: its nth value hashes seed + n·step.
 */
export async function groundNoiseOnGpu(device, size, channels) {
  const sums = channels.map((layers, c) => {
    const norm = layers.reduce((n, [, , amp]) => n + amp, 0);
    const terms = layers.map(([period, seed, amp]) => `value(uv, ${period}u, ${seed}u) * ${amp.toFixed(8)}`).join(' + ');
    return `raw[${c}] = (${terms}) / ${norm.toFixed(8)};`;
  }).join('\n      ');
  const wgsl = /* wgsl */`
    @group(0) @binding(0) var<storage, read_write> bounds: array<atomic<u32>, 8>;
    @group(0) @binding(1) var<storage, read_write> values: array<f32>;
    @group(0) @binding(2) var<storage, read_write> texels: array<u32>;
    const SIZE = ${size}u;
    fn lattice(seed: u32, n: u32) -> f32 {
      var t = seed + (n + 1u) * ${RNG_STEP}u;
      t = (t ^ (t >> 15u)) * (t | 1u);
      t = t ^ (t + (t ^ (t >> 7u)) * (t | 61u));
      return f32(t ^ (t >> 14u)) / 4294967296.0;
    }
    fn value(uv: vec2f, period: u32, seed: u32) -> f32 {
      let x = uv * f32(period);
      let i = vec2i(floor(x));
      let f = x - floor(x);
      let s = f * f * (3.0 - 2.0 * f);
      let p = i32(period);
      let i0 = vec2u((i % p + p) % p);
      let i1 = vec2u(((i + 1) % p + p) % p);
      let a = lattice(seed, i0.y * period + i0.x);
      let b = lattice(seed, i0.y * period + i1.x);
      let c = lattice(seed, i1.y * period + i0.x);
      let d = lattice(seed, i1.y * period + i1.x);
      return a + (b - a) * s.x + (c - a) * s.y + (a - b - c + d) * s.x * s.y;
    }
    @compute @workgroup_size(8, 8) fn pass0(@builtin(global_invocation_id) id: vec3u) {
      if (any(id.xy >= vec2u(SIZE))) { return; }
      let uv = vec2f(id.xy) / f32(SIZE);
      var raw: array<f32, 4>;
      ${sums}
      let at = (id.y * SIZE + id.x) * 4u;
      for (var c = 0u; c < 4u; c++) {
        values[at + c] = raw[c];
        // Non-negative floats order as their bits do.
        atomicMin(&bounds[c], bitcast<u32>(raw[c]));
        atomicMax(&bounds[4u + c], bitcast<u32>(raw[c]));
      }
    }
    @compute @workgroup_size(8, 8) fn pass1(@builtin(global_invocation_id) id: vec3u) {
      if (any(id.xy >= vec2u(SIZE))) { return; }
      let at = (id.y * SIZE + id.x) * 4u;
      var packed = 0u;
      for (var c = 0u; c < 4u; c++) {
        let lo = bitcast<f32>(atomicLoad(&bounds[c]));
        let hi = bitcast<f32>(atomicLoad(&bounds[4u + c]));
        packed |= u32(round((values[at + c] - lo) / (hi - lo) * 255.0)) << (8u * c);
      }
      texels[id.y * SIZE + id.x] = packed;
    }`;
  const bounds = new Uint32Array([~0 >>> 0, ~0 >>> 0, ~0 >>> 0, ~0 >>> 0, 0, 0, 0, 0]);
  const groups = Math.ceil(size / 8);
  return run(device, wgsl, [[groups, groups, 1], [groups, groups, 1]], [
    { size: bounds.byteLength, data: bounds },
    { size: size * size * 16 },
    { size: size * size * 4 },
  ], 2);
}
