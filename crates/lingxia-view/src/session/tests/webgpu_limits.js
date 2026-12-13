// Requests every limit the adapter reports and uses each at its value, all at once where a
// pipeline holds them together. Capacities past 16 MiB are bound at 16 MiB.
const a = await gpu.requestAdapter();
const requiredLimits = {};
for (const name in a.limits) requiredLimits[name] = a.limits[name];
const d = await a.requestDevice({ requiredLimits });
const L = d.limits;
out.push(Object.keys(requiredLimits).filter(name => L[name] !== requiredLimits[name]).join(' ') || 'same');
d.pushErrorScope('validation');
const MiB16 = 1 << 24;
const read = async (copy, size) => {
  const back = d.createBuffer({ size, usage: GPUBufferUsage.MAP_READ | GPUBufferUsage.COPY_DST });
  const e = d.createCommandEncoder();
  copy(e, back);
  d.queue.submit([e.finish()]);
  await back.mapAsync(GPUMapMode.READ);
  return back.getMappedRange().slice(0);
};
const texel = (texture, origin) => read((e, back) => e.copyTextureToBuffer(
  { texture, origin }, { buffer: back, bytesPerRow: 256 }, [1, 1, 1]), 256);

// One compute stage with every per-stage binding count, the dynamic ones at aligned offsets,
// the last group and the highest binding number. Names never shadow a type: a uniform named
// `u32` (the 33rd) would make every `array<u32>` an error.
{
  const S = L.maxStorageBuffersPerShaderStage, U = L.maxUniformBuffersPerShaderStage;
  const T = L.maxSampledTexturesPerShaderStage, M = L.maxSamplersPerShaderStage;
  const W = L.maxStorageTexturesPerShaderStage, G = L.maxBindGroups;
  const DS = L.maxDynamicStorageBuffersPerPipelineLayout, DU = Math.min(L.maxDynamicUniformBuffersPerPipelineLayout, U);
  const alignS = L.minStorageBufferOffsetAlignment, alignU = L.minUniformBufferOffsetAlignment;
  const SB = Math.min(L.maxStorageBufferBindingSize, MiB16), UB = Math.min(L.maxUniformBufferBindingSize, MiB16);
  const wgsl = [], first = [], firstEntries = [], last = [], lastEntries = [];
  let n = 0, body = 'var total = 0u;\n';
  const storage = [];
  for (let i = 0; i < S; i++) {
    const binding = i === S - 1 ? L.maxBindingsPerBindGroup - 1 : n++, dynamic = i >= S - DS, size = i ? 16 : SB;
    const buffer = d.createBuffer({ size: alignS + size, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_DST | GPUBufferUsage.COPY_SRC });
    d.queue.writeBuffer(buffer, alignS, new Uint32Array([i + 1]));
    storage.push(buffer);
    wgsl.push(`@group(0) @binding(${binding}) var<storage, read_write> sb${i}: array<u32>;`);
    first.push({ binding, visibility: GPUShaderStage.COMPUTE, buffer: { type: 'storage', hasDynamicOffset: dynamic } });
    firstEntries.push({ binding, resource: { buffer, offset: dynamic ? 0 : alignS, size } });
    if (i) body += `total += sb${i}[0];\n`;
  }
  d.queue.writeBuffer(storage[0], alignS + SB - 4, new Uint32Array([77]));
  for (let j = 0; j < U; j++) {
    const dynamic = j >= U - DU, size = j ? 16 : UB;
    const buffer = d.createBuffer({ size: alignU + size, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    d.queue.writeBuffer(buffer, alignU, new Uint32Array([j + 100]));
    wgsl.push(`@group(${G - 1}) @binding(${j}) var<uniform> ub${j}: vec4u;`);
    last.push({ binding: j, visibility: GPUShaderStage.COMPUTE, buffer: { type: 'uniform', hasDynamicOffset: dynamic } });
    lastEntries.push({ binding: j, resource: { buffer, offset: dynamic ? 0 : alignU, size } });
    body += `total += ub${j}.x;\n`;
  }
  for (let k = 0; k < T; k++) {
    const binding = n++, texture = d.createTexture({ size: [1, 1], format: 'r32float', usage: GPUTextureUsage.TEXTURE_BINDING | GPUTextureUsage.COPY_DST });
    d.queue.writeTexture({ texture }, new Float32Array([k + 1000]), { bytesPerRow: 4 }, [1, 1]);
    wgsl.push(`@group(0) @binding(${binding}) var tx${k}: texture_2d<f32>;`);
    first.push({ binding, visibility: GPUShaderStage.COMPUTE, texture: { sampleType: 'unfilterable-float' } });
    firstEntries.push({ binding, resource: texture.createView() });
    body += `total += u32(textureLoad(tx${k}, vec2i(0), 0).x);\n`;
  }
  for (let k = 0; k < M; k++) {
    const binding = n++;
    wgsl.push(`@group(0) @binding(${binding}) var sp${k}: sampler;`);
    first.push({ binding, visibility: GPUShaderStage.COMPUTE, sampler: { type: 'non-filtering' } });
    firstEntries.push({ binding, resource: d.createSampler() });
    body += `total += u32(textureSampleLevel(tx0, sp${k}, vec2f(0.5), 0.0).x);\n`;
  }
  let lastStorageTexture;
  for (let k = 0; k < W; k++) {
    const binding = n++;
    lastStorageTexture = d.createTexture({ size: [1, 1], format: 'r32uint', usage: GPUTextureUsage.STORAGE_BINDING | GPUTextureUsage.COPY_SRC });
    wgsl.push(`@group(0) @binding(${binding}) var wt${k}: texture_storage_2d<r32uint, write>;`);
    first.push({ binding, visibility: GPUShaderStage.COMPUTE, storageTexture: { access: 'write-only', format: 'r32uint' } });
    firstEntries.push({ binding, resource: lastStorageTexture.createView() });
    body += `textureStore(wt${k}, vec2i(0), vec4u(${k + 1}u));\n`;
  }
  body += 'sb0[0] = total;\nsb0[1] = sb0[arrayLength(&sb0) - 1u];\n';
  const module = d.createShaderModule({ code: `${wgsl.join('\n')}\n@compute @workgroup_size(1) fn main() {\n${body}}` });
  const layouts = [];
  for (let g = 0; g < G; g++) layouts.push(d.createBindGroupLayout({ entries: g === 0 ? first : g === G - 1 ? last : [] }));
  const pipeline = d.createComputePipeline({ layout: d.createPipelineLayout({ bindGroupLayouts: layouts }), compute: { module } });
  const e = d.createCommandEncoder(), pass = e.beginComputePass();
  pass.setPipeline(pipeline);
  // Every dynamic buffer of a group sits at its alignment, so binding order needs no sort.
  const offsets = (entries, align) => entries.filter(entry => entry.buffer?.hasDynamicOffset).map(() => align);
  for (let g = 0; g < G; g++) {
    const entries = g === 0 ? firstEntries : g === G - 1 ? lastEntries : [];
    const dynamic = g === 0 ? offsets(first, alignS) : g === G - 1 ? offsets(last, alignU) : [];
    pass.setBindGroup(g, d.createBindGroup({ layout: layouts[g], entries }), dynamic);
  }
  pass.dispatchWorkgroups(1);
  pass.end();
  d.queue.submit([e.finish()]);
  const got = new Uint32Array(await read((e, back) => e.copyBufferToBuffer(storage[0], alignS, back, 0, 8), 8));
  let want = 0;
  for (let i = 1; i < S; i++) want += i + 1;
  for (let j = 0; j < U; j++) want += j + 100;
  for (let k = 0; k < T; k++) want += k + 1000;
  want += M * 1000;
  out.push(got[0] === want ? 'bindings' : `bindings ${got[0]} not ${want}`, got[1]);
  out.push(new Uint32Array(await texel(lastStorageTexture, [0, 0]))[0] === W ? 'storage textures' : 'storage textures wrong');
}

// The largest workgroup with all its storage, and the most workgroups in one dimension.
{
  const X = Math.min(L.maxComputeWorkgroupSizeX, L.maxComputeInvocationsPerWorkgroup);
  const N = L.maxComputeWorkgroupStorageSize / 4, groups = L.maxComputeWorkgroupsPerDimension;
  const o = d.createBuffer({ size: 8, usage: GPUBufferUsage.STORAGE | GPUBufferUsage.COPY_SRC });
  const module = d.createShaderModule({ code: `
var<workgroup> wg: array<atomic<u32>, ${N}>;
@group(0) @binding(0) var<storage, read_write> o: array<atomic<u32>, 2>;
@compute @workgroup_size(${X}) fn wide(@builtin(local_invocation_index) i: u32) {
  atomicAdd(&wg[${N - 1}], 1u);
  workgroupBarrier();
  if (i == 0u) { atomicAdd(&o[0], atomicLoad(&wg[${N - 1}])); }
}
@compute @workgroup_size(1) fn many() { atomicAdd(&o[1], 1u); }` });
  const e = d.createCommandEncoder(), pass = e.beginComputePass();
  for (const [entryPoint, count] of [['wide', 1], ['many', groups]]) {
    const pipeline = d.createComputePipeline({ layout: 'auto', compute: { module, entryPoint } });
    pass.setPipeline(pipeline);
    pass.setBindGroup(0, d.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: o } }] }));
    pass.dispatchWorkgroups(count);
  }
  pass.end();
  d.queue.submit([e.finish()]);
  const got = new Uint32Array(await read((e, back) => e.copyBufferToBuffer(o, 0, back, 0, 8), 8));
  out.push(got[0] === X && got[1] === groups ? 'workgroups' : `workgroups ${got[0]}/${X} ${got[1]}/${groups}`);
}

// Every vertex buffer and attribute, the widest stride, every inter-stage variable and every
// color attachment of one render pipeline.
{
  const VB = L.maxVertexBuffers, A = L.maxVertexAttributes, IV = L.maxInterStageShaderVariables;
  const C = L.maxColorAttachments, per = Math.ceil(A / VB);
  const buffers = [], layouts = [];
  for (let b = 0; b < VB; b++) {
    const arrayStride = b === VB - 1 ? L.maxVertexBufferArrayStride : per * 4;
    const buffer = d.createBuffer({ size: 3 * arrayStride, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
    const ones = new Float32Array(3 * arrayStride / 4).fill(1);
    d.queue.writeBuffer(buffer, 0, ones);
    buffers.push(buffer);
    layouts.push({ arrayStride, attributes: [] });
  }
  const inputs = [];
  for (let at = 0; at < A; at++) {
    layouts[at % VB].attributes.push({ shaderLocation: at, offset: 4 * Math.floor(at / VB), format: 'float32' });
    inputs.push(`@location(${at}) a${at}: f32`);
  }
  const varyings = [], outputs = [];
  for (let v = 0; v < IV; v++) varyings.push(`@location(${v}) @interpolate(flat) v${v}: u32`);
  for (let c = 0; c < C; c++) outputs.push(`@location(${c}) o${c}: u32`);
  const sum = [...Array(A).keys()].map(at => `i.a${at}`).join(' + ');
  const module = d.createShaderModule({ code: `
struct In { ${inputs.join(', ')} }
struct Mid { @builtin(position) p: vec4f, ${varyings.join(', ')} }
struct Out { ${outputs.join(', ')} }
@vertex fn vs(@builtin(vertex_index) k: u32, i: In) -> Mid {
  var m: Mid;
  m.p = vec4f(select(-1.0, 3.0, k == 1u), select(-1.0, 3.0, k == 2u), 0.0, 1.0);
  let ok = ${sum} == ${A}.0;
  ${[...Array(IV).keys()].map(v => `m.v${v} = select(0u, ${v + 1}u, ok);`).join('\n  ')}
  return m;
}
@fragment fn fs(m: Mid) -> Out {
  var o: Out;
  let ok = ${[...Array(IV).keys()].map(v => `m.v${v}`).join(' + ')} == ${IV * (IV + 1) / 2}u;
  ${[...Array(C).keys()].map(c => `o.o${c} = select(0u, ${c + 1}u, ok);`).join('\n  ')}
  return o;
}` });
  const targets = [...Array(C)].map(() => ({ format: 'r8uint' }));
  const pipeline = d.createRenderPipeline({ layout: 'auto', vertex: { module, buffers: layouts }, fragment: { module, targets } });
  const textures = targets.map(() => d.createTexture({ size: [1, 1], format: 'r8uint', usage: GPUTextureUsage.RENDER_ATTACHMENT | GPUTextureUsage.COPY_SRC }));
  const e = d.createCommandEncoder();
  const pass = e.beginRenderPass({ colorAttachments: textures.map(t => ({ view: t.createView(), loadOp: 'clear', storeOp: 'store' })) });
  pass.setPipeline(pipeline);
  buffers.forEach((buffer, slot) => pass.setVertexBuffer(slot, buffer));
  pass.draw(3);
  pass.end();
  d.queue.submit([e.finish()]);
  out.push(new Uint8Array(await texel(textures[C - 1], [0, 0]))[0] === C ? 'render' : 'render wrong');
}

// A texel at the far end of each texture dimension.
for (const [dimension, size, origin] of [
  ['1d', [L.maxTextureDimension1D, 1, 1], [L.maxTextureDimension1D - 1, 0, 0]],
  ['2d', [L.maxTextureDimension2D, 1, 1], [L.maxTextureDimension2D - 1, 0, 0]],
  ['3d', [1, 1, L.maxTextureDimension3D], [0, 0, L.maxTextureDimension3D - 1]],
  ['2d', [1, 1, L.maxTextureArrayLayers], [0, 0, L.maxTextureArrayLayers - 1]],
]) {
  const texture = d.createTexture({ dimension, size, format: 'r8uint', usage: GPUTextureUsage.COPY_DST | GPUTextureUsage.COPY_SRC });
  d.queue.writeTexture({ texture, origin }, new Uint8Array([9]), { bytesPerRow: 256 }, [1, 1, 1]);
  out.push(new Uint8Array(await texel(texture, origin))[0]);
}
const error = await d.popErrorScope();
out.push(error ? error.message : 'no error');
d.destroy();
