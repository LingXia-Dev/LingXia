// Pass timestamps around real work, resolved at two offsets: in nanoseconds, in order, and no
// longer than the wall time the work took nor much shorter.
const a = await gpu.requestAdapter();
if (!a.features.has('timestamp-query')) {
  out.push('no timestamp-query');
} else {
  const d = await a.requestDevice({ requiredFeatures: ['timestamp-query'] });
  d.pushErrorScope('validation');
  const U = GPUBufferUsage;
  const set = d.createQuerySet({ type: 'timestamp', count: 4 });
  const work = d.createShaderModule({ code: `
@group(0) @binding(0) var<storage, read_write> sink: array<f32>;
@compute @workgroup_size(64) fn spin(@builtin(global_invocation_id) id: vec3u) {
  var x = f32(id.x);
  for (var i = 0u; i < 20000u; i++) { x = fract(sin(x) * 43758.5453 + f32(i)); }
  sink[id.x] = x;
}
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), 0.0, 1.0);
}
@fragment fn fs() -> @location(0) vec4f { return vec4f(1.0); }` });
  const spin = d.createComputePipeline({ layout: 'auto', compute: { module: work, entryPoint: 'spin' } });
  const draw = d.createRenderPipeline({ layout: 'auto', vertex: { module: work, entryPoint: 'vs' }, fragment: { module: work, entryPoint: 'fs', targets: [{ format: 'rgba8unorm' }] } });
  const sink = d.createBuffer({ size: 64 * 256 * 4, usage: U.STORAGE });
  const target = d.createTexture({ size: [256, 256], format: 'rgba8unorm', usage: GPUTextureUsage.RENDER_ATTACHMENT });
  const resolved = d.createBuffer({ size: 512, usage: U.QUERY_RESOLVE | U.COPY_SRC });
  const back = d.createBuffer({ size: 512, usage: U.MAP_READ | U.COPY_DST });
  let ordered = true, short = true, close = false;
  const timestamps = [];
  // Scale errors are 50-fold (Adreno's 52 ns ticks): the bounds only need to catch those. Other
  // work on the GPU lengthens the wait and never shortens it, so one quiet run in ten is enough.
  for (let run = 0; run < 10 && !close; run++) {
    const e = d.createCommandEncoder();
    const c = e.beginComputePass({ timestampWrites: { querySet: set, beginningOfPassWriteIndex: 0, endOfPassWriteIndex: 1 } });
    c.setPipeline(spin);
    c.setBindGroup(0, d.createBindGroup({ layout: spin.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: sink } }] }));
    c.dispatchWorkgroups(256);
    c.end();
    const r = e.beginRenderPass({
      colorAttachments: [{ view: target.createView(), loadOp: 'clear', storeOp: 'store' }],
      timestampWrites: { querySet: set, beginningOfPassWriteIndex: 2, endOfPassWriteIndex: 3 },
    });
    r.setPipeline(draw);
    r.draw(3);
    r.end();
    e.resolveQuerySet(set, 0, 2, resolved, 0);
    e.resolveQuerySet(set, 2, 2, resolved, 256);
    e.copyBufferToBuffer(resolved, 0, back, 0, 512);
    const started = performance.now();
    d.queue.submit([e.finish()]);
    await d.queue.onSubmittedWorkDone();
    const wallNs = (performance.now() - started) * 1e6;
    await back.mapAsync(GPUMapMode.READ);
    const stamps = new BigUint64Array(back.getMappedRange());
    const [computeStart, computeEnd, renderStart, renderEnd] = [stamps[0], stamps[1], stamps[32], stamps[33]];
    const computeNs = Number(computeEnd - computeStart);
    back.unmap();
    // Passes without a dependency may overlap, so only each pass's own order holds.
    ordered &&= computeStart > 0n && computeStart < computeEnd && renderStart > 0n && renderStart < renderEnd;
    short &&= computeNs <= wallNs * 1.2;
    close ||= computeNs * 20 >= wallNs;
    timestamps.push({ computeNs, wallNs, renderNs: Number(renderEnd - renderStart) });
  }
  out.push(`ordered ${ordered}`);
  out.push(`compute within wall ${short && close ? true : JSON.stringify(timestamps)}`);
  const error = await d.popErrorScope();
  out.push(error ? error.message : 'no error');
  d.destroy();
}
