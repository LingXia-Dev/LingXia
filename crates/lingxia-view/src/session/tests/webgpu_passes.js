// Occlusion queries, render bundles, compute passes and indirect draws and dispatches, each
// checked by what it leaves in memory.
const d = await (await gpu.requestAdapter()).requestDevice();
d.pushErrorScope('validation');
const U = GPUBufferUsage;
const readBuffer = async (source, offset, size) => {
  const back = d.createBuffer({ size, usage: U.MAP_READ | U.COPY_DST });
  const e = d.createCommandEncoder();
  e.copyBufferToBuffer(source, offset, back, 0, size);
  d.queue.submit([e.finish()]);
  await back.mapAsync(GPUMapMode.READ);
  return back.getMappedRange().slice(0);
};
const pixel = async texture => {
  const back = d.createBuffer({ size: 256, usage: U.MAP_READ | U.COPY_DST });
  const e = d.createCommandEncoder();
  e.copyTextureToBuffer({ texture }, { buffer: back, bytesPerRow: 256 }, [1, 1]);
  d.queue.submit([e.finish()]);
  await back.mapAsync(GPUMapMode.READ);
  return [...new Uint8Array(back.getMappedRange(0, 4))].join('/');
};
const target = () => d.createTexture({ size: [1, 1], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC });
const pass = (e, texture, extra = {}) => e.beginRenderPass({ colorAttachments: [{ view: texture.createView(), loadOp: 'clear', storeOp: 'store', clearValue: [0, 0, 0, 1] }], ...extra });
// A full-screen triangle whose colour comes from a uniform and whose depth from a vertex buffer.
const module = d.createShaderModule({ code: `
@group(0) @binding(0) var<uniform> colour: vec4f;
@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) z: f32) -> @builtin(position) vec4f {
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), z, 1.0);
}
@fragment fn fs() -> @location(0) vec4f { return colour; }` });
const counting = d.createShaderModule({ code: `
@group(0) @binding(0) var<storage, read_write> sums: array<atomic<u32>, 2>;
@compute @workgroup_size(4) fn count(@builtin(global_invocation_id) id: vec3u) {
  atomicAdd(&sums[0], 1u);
  atomicAdd(&sums[1], id.x);
}` });
const pipeline = (depth = false) => d.createRenderPipeline({
  layout: 'auto',
  vertex: { module, entryPoint: 'vs', buffers: [{ arrayStride: 4, attributes: [{ shaderLocation: 0, offset: 0, format: 'float32' }] }] },
  fragment: { module, entryPoint: 'fs', targets: [{ format: 'rgba8unorm' }] },
  ...(depth ? { depthStencil: { format: 'depth24plus', depthWriteEnabled: false, depthCompare: 'less' } } : {}),
});
const uniform = rgba => {
  const buffer = d.createBuffer({ size: 16, usage: U.UNIFORM | U.COPY_DST });
  d.queue.writeBuffer(buffer, 0, new Float32Array(rgba));
  return buffer;
};
const depths = d.createBuffer({ size: 12, usage: U.VERTEX | U.COPY_DST });
d.queue.writeBuffer(depths, 0, new Float32Array([0.5, 0.5, 0.5]));
const plain = pipeline();
const group = (p, rgba) => d.createBindGroup({ layout: p.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: uniform(rgba) } }] });

// Occlusion: a triangle in front of the cleared depth passes samples, one behind it none.
{
  const p = pipeline(true), set = d.createQuerySet({ type: 'occlusion', count: 2 });
  const depth = d.createTexture({ size: [4, 4], format: 'depth24plus', usage: GPUTextureUsage.RENDER_ATTACHMENT });
  const colour = d.createTexture({ size: [4, 4], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT });
  const near = d.createBuffer({ size: 12, usage: U.VERTEX | U.COPY_DST }), far = d.createBuffer({ size: 12, usage: U.VERTEX | U.COPY_DST });
  d.queue.writeBuffer(near, 0, new Float32Array([0.2, 0.2, 0.2]));
  d.queue.writeBuffer(far, 0, new Float32Array([0.9, 0.9, 0.9]));
  const resolved = d.createBuffer({ size: 16, usage: U.QUERY_RESOLVE | U.COPY_SRC });
  const e = d.createCommandEncoder();
  const r = e.beginRenderPass({
    colorAttachments: [{ view: colour.createView(), loadOp: 'clear', storeOp: 'store' }],
    depthStencilAttachment: { view: depth.createView(), depthClearValue: 0.5, depthLoadOp: 'clear', depthStoreOp: 'store' },
    occlusionQuerySet: set,
  });
  r.setPipeline(p);
  r.setBindGroup(0, group(p, [1, 1, 1, 1]));
  for (const [index, buffer] of [[0, near], [1, far]]) {
    r.beginOcclusionQuery(index);
    r.setVertexBuffer(0, buffer);
    r.draw(3);
    r.endOcclusionQuery();
  }
  r.end();
  e.resolveQuerySet(set, 0, 2, resolved, 0);
  d.queue.submit([e.finish()]);
  const counts = new BigUint64Array(await readBuffer(resolved, 0, 16));
  out.push(`occlusion ${counts[0] > 0n} ${counts[1] === 0n}`);
}

// A render bundle replays its pipeline, groups and buffers in two passes.
{
  const encoder = d.createRenderBundleEncoder({ colorFormats: ['rgba8unorm'] });
  encoder.setPipeline(plain);
  encoder.setBindGroup(0, group(plain, [0, 1, 0, 1]));
  encoder.setVertexBuffer(0, depths);
  encoder.draw(3);
  const bundle = encoder.finish();
  const first = target(), second = target(), e = d.createCommandEncoder();
  for (const texture of [first, second]) {
    const r = pass(e, texture);
    r.executeBundles([bundle]);
    r.end();
  }
  d.queue.submit([e.finish()]);
  out.push(`bundle ${await pixel(first)} ${await pixel(second)}`);
}

// A compute pass: a direct dispatch of 3 groups and an indirect one of 2, read from an offset.
{
  const count = d.createComputePipeline({ layout: 'auto', compute: { module: counting, entryPoint: 'count' } });
  const sums = d.createBuffer({ size: 8, usage: U.STORAGE | U.COPY_SRC });
  const args = d.createBuffer({ size: 16, usage: U.INDIRECT | U.COPY_DST });
  d.queue.writeBuffer(args, 4, new Uint32Array([2, 1, 1]));
  const e = d.createCommandEncoder(), c = e.beginComputePass();
  c.setPipeline(count);
  c.setBindGroup(0, d.createBindGroup({ layout: count.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: sums } }] }));
  c.dispatchWorkgroups(3);
  c.dispatchWorkgroupsIndirect(args, 4);
  c.end();
  d.queue.submit([e.finish()]);
  const got = new Uint32Array(await readBuffer(sums, 0, 8));
  // 12 invocations with ids 0..11, then 8 with ids 0..7.
  out.push(`compute ${got[0]} ${got[1]}`);
}

// Indirect draws, plain and indexed, from offsets into one argument buffer.
{
  const args = d.createBuffer({ size: 64, usage: U.INDIRECT | U.COPY_DST });
  d.queue.writeBuffer(args, 4, new Uint32Array([3, 1, 0, 0]));
  d.queue.writeBuffer(args, 32, new Uint32Array([3, 1, 0, 0, 0]));
  const indices = d.createBuffer({ size: 8, usage: U.INDEX | U.COPY_DST });
  d.queue.writeBuffer(indices, 0, new Uint16Array([0, 1, 2, 0]));
  const plainTarget = target(), indexedTarget = target(), e = d.createCommandEncoder();
  for (const [texture, rgba, draw] of [
    [plainTarget, [1, 0, 0, 1], r => r.drawIndirect(args, 4)],
    [indexedTarget, [0, 0, 1, 1], r => { r.setIndexBuffer(indices, 'uint16'); r.drawIndexedIndirect(args, 32); }],
  ]) {
    const r = pass(e, texture);
    r.setPipeline(plain);
    r.setBindGroup(0, group(plain, rgba));
    r.setVertexBuffer(0, depths);
    draw(r);
    r.end();
  }
  d.queue.submit([e.finish()]);
  out.push(`indirect ${await pixel(plainTarget)} ${await pixel(indexedTarget)}`);
}
const error = await d.popErrorScope();
out.push(error ? error.message : 'no error');
d.destroy();
