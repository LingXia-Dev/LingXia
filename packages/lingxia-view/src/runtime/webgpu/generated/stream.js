// Generated from contracts/view/webgpu-stream.json; do not edit.
// The opcode table and one encoder per op. Scalar arguments arrive unconverted and are converted
// here with the IDL fast paths; ids arrive resolved. Dictionaries and unions go through the stream's
// table walker (encode.js), which converts as it writes and rolls the command back on a throw.
import { u32, i32, u64, float, double, string, enumIndex, clampU16, F64, F64W } from '../encode-support.js';

export const OP_BITS = 10;
/** Type codes of the tables below. */
export const T = Object.freeze({"u32":0,"i32":1,"u64":2,"f32":3,"f64":4,"bool":5,"u16c":6,"str":7,"bytes":8,"enum":9,"id":10,"anyId":11,"new":12,"opt":13,"list":14,"record":15,"dict":16,"union":17});
export const KINDS = Object.freeze(["buffer","texture","textureView","sampler","bindGroupLayout","pipelineLayout","bindGroup","shaderModule","renderPipeline","computePipeline","commandEncoder","renderPassEncoder","computePassEncoder","commandBuffer","renderBundleEncoder","renderBundle","querySet"]);
export const KIND = Object.freeze({ buffer: 0, texture: 1, textureView: 2, sampler: 3, bindGroupLayout: 4, pipelineLayout: 5, bindGroup: 6, shaderModule: 7, renderPipeline: 8, computePipeline: 9, commandEncoder: 10, renderPassEncoder: 11, computePassEncoder: 12, commandBuffer: 13, renderBundleEncoder: 14, renderBundle: 15, querySet: 16 });
export const UNIONS = Object.freeze(["Extent3D","Origin3D","Color","BindingResource","Layout"]);
export const ENUM_NAMES = Object.freeze(["GPUTextureFormat","GPUTextureDimension","GPUTextureViewDimension","GPUTextureAspect","GPUAddressMode","GPUFilterMode","GPUMipmapFilterMode","GPUCompareFunction","GPUBufferBindingType","GPUSamplerBindingType","GPUTextureSampleType","GPUStorageTextureAccess","GPUVertexStepMode","GPUVertexFormat","GPUPrimitiveTopology","GPUIndexFormat","GPUFrontFace","GPUCullMode","GPUStencilOperation","GPUBlendOperation","GPUBlendFactor","GPULoadOp","GPUStoreOp","GPUQueryType","GPUErrorFilter"]);
export const ENUMS = [
  ["r8unorm","r8snorm","r8uint","r8sint","r16unorm","r16snorm","r16uint","r16sint","r16float","rg8unorm","rg8snorm","rg8uint","rg8sint","r32uint","r32sint","r32float","rg16unorm","rg16snorm","rg16uint","rg16sint","rg16float","rgba8unorm","rgba8unorm-srgb","rgba8snorm","rgba8uint","rgba8sint","bgra8unorm","bgra8unorm-srgb","rgb9e5ufloat","rgb10a2uint","rgb10a2unorm","rg11b10ufloat","rg32uint","rg32sint","rg32float","rgba16unorm","rgba16snorm","rgba16uint","rgba16sint","rgba16float","rgba32uint","rgba32sint","rgba32float","stencil8","depth16unorm","depth24plus","depth24plus-stencil8","depth32float","depth32float-stencil8","bc1-rgba-unorm","bc1-rgba-unorm-srgb","bc2-rgba-unorm","bc2-rgba-unorm-srgb","bc3-rgba-unorm","bc3-rgba-unorm-srgb","bc4-r-unorm","bc4-r-snorm","bc5-rg-unorm","bc5-rg-snorm","bc6h-rgb-ufloat","bc6h-rgb-float","bc7-rgba-unorm","bc7-rgba-unorm-srgb","etc2-rgb8unorm","etc2-rgb8unorm-srgb","etc2-rgb8a1unorm","etc2-rgb8a1unorm-srgb","etc2-rgba8unorm","etc2-rgba8unorm-srgb","eac-r11unorm","eac-r11snorm","eac-rg11unorm","eac-rg11snorm","astc-4x4-unorm","astc-4x4-unorm-srgb","astc-5x4-unorm","astc-5x4-unorm-srgb","astc-5x5-unorm","astc-5x5-unorm-srgb","astc-6x5-unorm","astc-6x5-unorm-srgb","astc-6x6-unorm","astc-6x6-unorm-srgb","astc-8x5-unorm","astc-8x5-unorm-srgb","astc-8x6-unorm","astc-8x6-unorm-srgb","astc-8x8-unorm","astc-8x8-unorm-srgb","astc-10x5-unorm","astc-10x5-unorm-srgb","astc-10x6-unorm","astc-10x6-unorm-srgb","astc-10x8-unorm","astc-10x8-unorm-srgb","astc-10x10-unorm","astc-10x10-unorm-srgb","astc-12x10-unorm","astc-12x10-unorm-srgb","astc-12x12-unorm","astc-12x12-unorm-srgb"],
  ["1d","2d","3d"],
  ["1d","2d","2d-array","cube","cube-array","3d"],
  ["all","stencil-only","depth-only"],
  ["clamp-to-edge","repeat","mirror-repeat"],
  ["nearest","linear"],
  ["nearest","linear"],
  ["never","less","equal","less-equal","greater","not-equal","greater-equal","always"],
  ["uniform","storage","read-only-storage"],
  ["filtering","non-filtering","comparison"],
  ["float","unfilterable-float","depth","sint","uint"],
  ["write-only","read-only","read-write"],
  ["vertex","instance"],
  ["uint8","uint8x2","uint8x4","sint8","sint8x2","sint8x4","unorm8","unorm8x2","unorm8x4","snorm8","snorm8x2","snorm8x4","uint16","uint16x2","uint16x4","sint16","sint16x2","sint16x4","unorm16","unorm16x2","unorm16x4","snorm16","snorm16x2","snorm16x4","float16","float16x2","float16x4","float32","float32x2","float32x3","float32x4","uint32","uint32x2","uint32x3","uint32x4","sint32","sint32x2","sint32x3","sint32x4","unorm10-10-10-2","unorm8x4-bgra","snorm10-10-10-2"],
  ["point-list","line-list","line-strip","triangle-list","triangle-strip"],
  ["uint16","uint32"],
  ["ccw","cw"],
  ["none","front","back"],
  ["keep","zero","replace","invert","increment-clamp","decrement-clamp","increment-wrap","decrement-wrap"],
  ["add","subtract","reverse-subtract","min","max"],
  ["zero","one","src","one-minus-src","src-alpha","one-minus-src-alpha","dst","one-minus-dst","dst-alpha","one-minus-dst-alpha","src-alpha-saturated","constant","one-minus-constant","src1","one-minus-src1","src1-alpha","one-minus-src1-alpha"],
  ["load","clear"],
  ["store","discard"],
  ["occlusion","timestamp"],
  ["validation","out-of-memory","internal"],
];
/** Per enum, value → index. */
export const ENUM_INDEX = ENUMS.map(values => new Map(values.map((value, index) => [value, index])));
/** `[name, [[member, type, mode, default?]]]`: mode 0 required, 1 defaulted, 2 optional. */
export const DICTS = [
  ["GPUExtent3DDict",[["width",[0],0],["height",[0],1,1],["depthOrArrayLayers",[0],1,1]]],
  ["GPUOrigin3DDict",[["x",[0],1,0],["y",[0],1,0],["z",[0],1,0]]],
  ["GPUColorDict",[["r",[4],0],["g",[4],0],["b",[4],0],["a",[4],0]]],
  ["GPUBindingResourceWire",[["resource",[10,15,0],0],["offset",[2],1,0],["size",[2],2]]],
  ["GPUBufferDescriptor",[["label",[7],1,""],["size",[2],0],["usage",[0],0],["mappedAtCreation",[5],1,false]]],
  ["GPUTextureDescriptor",[["label",[7],1,""],["size",[17,0,[16,0]],0],["mipLevelCount",[0],1,1],["sampleCount",[0],1,1],["dimension",[9,1],1,"2d"],["format",[9,0],0],["usage",[0],0],["viewFormats",[14,[9,0]],1,[]],["textureBindingViewDimension",[9,2],2]]],
  ["GPUTextureViewDescriptor",[["label",[7],1,""],["format",[9,0],2],["dimension",[9,2],2],["usage",[0],1,0],["aspect",[9,3],1,"all"],["baseMipLevel",[0],1,0],["mipLevelCount",[0],2],["baseArrayLayer",[0],1,0],["arrayLayerCount",[0],2],["swizzle",[7],1,"rgba"]]],
  ["GPUSamplerDescriptor",[["label",[7],1,""],["addressModeU",[9,4],1,"clamp-to-edge"],["addressModeV",[9,4],1,"clamp-to-edge"],["addressModeW",[9,4],1,"clamp-to-edge"],["magFilter",[9,5],1,"nearest"],["minFilter",[9,5],1,"nearest"],["mipmapFilter",[9,6],1,"nearest"],["lodMinClamp",[3],1,0],["lodMaxClamp",[3],1,32],["compare",[9,7],2],["maxAnisotropy",[6],1,1]]],
  ["GPUBufferBindingLayout",[["type",[9,8],1,"uniform"],["hasDynamicOffset",[5],1,false],["minBindingSize",[2],1,0]]],
  ["GPUSamplerBindingLayout",[["type",[9,9],1,"filtering"]]],
  ["GPUTextureBindingLayout",[["sampleType",[9,10],1,"float"],["viewDimension",[9,2],1,"2d"],["multisampled",[5],1,false]]],
  ["GPUStorageTextureBindingLayout",[["access",[9,11],1,"write-only"],["format",[9,0],0],["viewDimension",[9,2],1,"2d"]]],
  ["GPUBindGroupLayoutEntry",[["binding",[0],0],["visibility",[0],0],["buffer",[16,8],2],["sampler",[16,9],2],["texture",[16,10],2],["storageTexture",[16,11],2]]],
  ["GPUBindGroupLayoutDescriptor",[["label",[7],1,""],["entries",[14,[16,12]],0]]],
  ["GPUPipelineLayoutDescriptor",[["label",[7],1,""],["bindGroupLayouts",[14,[10,16,1]],0]]],
  ["GPUBindGroupEntry",[["binding",[0],0],["resource",[17,3,[16,3]],0]]],
  ["GPUBindGroupDescriptor",[["label",[7],1,""],["layout",[10,16,0],0],["entries",[14,[16,15]],0]]],
  ["GPUShaderModuleDescriptor",[["label",[7],1,""],["code",[7],0]]],
  ["GPUProgrammableStage",[["module",[10,128,0],0],["entryPoint",[7],2],["constants",[15,[4]],1,{}]]],
  ["GPUComputePipelineDescriptor",[["label",[7],1,""],["layout",[17,4,[10,32,1]],0],["compute",[16,18],0]]],
  ["GPUVertexAttribute",[["format",[9,13],0],["offset",[2],0],["shaderLocation",[0],0]]],
  ["GPUVertexBufferLayout",[["arrayStride",[2],0],["stepMode",[9,12],1,"vertex"],["attributes",[14,[16,20]],0]]],
  ["GPUVertexState",[["module",[10,128,0],0],["entryPoint",[7],2],["constants",[15,[4]],1,{}],["buffers",[14,[13,[16,21]]],1,[]]]],
  ["GPUPrimitiveState",[["topology",[9,14],1,"triangle-list"],["stripIndexFormat",[9,15],2],["frontFace",[9,16],1,"ccw"],["cullMode",[9,17],1,"none"],["unclippedDepth",[5],1,false]]],
  ["GPUStencilFaceState",[["compare",[9,7],1,"always"],["failOp",[9,18],1,"keep"],["depthFailOp",[9,18],1,"keep"],["passOp",[9,18],1,"keep"]]],
  ["GPUDepthStencilState",[["format",[9,0],0],["depthWriteEnabled",[5],2],["depthCompare",[9,7],2],["stencilFront",[16,24],1,{}],["stencilBack",[16,24],1,{}],["stencilReadMask",[0],1,4294967295],["stencilWriteMask",[0],1,4294967295],["depthBias",[1],1,0],["depthBiasSlopeScale",[3],1,0],["depthBiasClamp",[3],1,0]]],
  ["GPUMultisampleState",[["count",[0],1,1],["mask",[0],1,4294967295],["alphaToCoverageEnabled",[5],1,false]]],
  ["GPUBlendComponent",[["operation",[9,19],1,"add"],["srcFactor",[9,20],1,"one"],["dstFactor",[9,20],1,"zero"]]],
  ["GPUBlendState",[["color",[16,27],0],["alpha",[16,27],0]]],
  ["GPUColorTargetState",[["format",[9,0],0],["blend",[16,28],2],["writeMask",[0],1,15]]],
  ["GPUFragmentState",[["module",[10,128,0],0],["entryPoint",[7],2],["constants",[15,[4]],1,{}],["targets",[14,[13,[16,29]]],0]]],
  ["GPURenderPipelineDescriptor",[["label",[7],1,""],["layout",[17,4,[10,32,1]],0],["vertex",[16,22],0],["primitive",[16,23],1,{}],["depthStencil",[16,25],2],["multisample",[16,26],1,{}],["fragment",[16,30],2]]],
  ["GPUCommandEncoderDescriptor",[["label",[7],1,""]]],
  ["GPUPassTimestampWrites",[["querySet",[10,65536,0],0],["beginningOfPassWriteIndex",[0],2],["endOfPassWriteIndex",[0],2]]],
  ["GPUComputePassDescriptor",[["label",[7],1,""],["timestampWrites",[16,33],2]]],
  ["GPURenderPassColorAttachment",[["view",[10,6,0],0],["depthSlice",[0],2],["resolveTarget",[10,6,0],2],["clearValue",[17,2,[16,2]],2],["loadOp",[9,21],0],["storeOp",[9,22],0]]],
  ["GPURenderPassDepthStencilAttachment",[["view",[10,6,0],0],["depthClearValue",[3],2],["depthLoadOp",[9,21],2],["depthStoreOp",[9,22],2],["depthReadOnly",[5],1,false],["stencilClearValue",[0],1,0],["stencilLoadOp",[9,21],2],["stencilStoreOp",[9,22],2],["stencilReadOnly",[5],1,false]]],
  ["GPURenderPassDescriptor",[["label",[7],1,""],["colorAttachments",[14,[13,[16,35]]],0],["depthStencilAttachment",[16,36],2],["occlusionQuerySet",[10,65536,0],2],["timestampWrites",[16,33],2],["maxDrawCount",[2],1,50000000]]],
  ["GPUCommandBufferDescriptor",[["label",[7],1,""]]],
  ["GPURenderBundleEncoderDescriptor",[["label",[7],1,""],["colorFormats",[14,[13,[9,0]]],0],["depthStencilFormat",[9,0],2],["sampleCount",[0],1,1],["depthReadOnly",[5],1,false],["stencilReadOnly",[5],1,false]]],
  ["GPURenderBundleDescriptor",[["label",[7],1,""]]],
  ["GPUQuerySetDescriptor",[["label",[7],1,""],["type",[9,23],0],["count",[0],0]]],
  ["GPUTexelCopyBufferLayout",[["offset",[2],1,0],["bytesPerRow",[0],2],["rowsPerImage",[0],2]]],
  ["GPUTexelCopyBufferInfo",[["offset",[2],1,0],["bytesPerRow",[0],2],["rowsPerImage",[0],2],["buffer",[10,1,0],0]]],
  ["GPUTexelCopyTextureInfo",[["texture",[10,2,0],0],["mipLevel",[0],1,0],["origin",[17,1,[16,1]],1,{}],["aspect",[9,3],1,"all"]]],
  ["GPUCopyExternalImageDestInfo",[["texture",[10,2,0],0],["mipLevel",[0],1,0],["origin",[17,1,[16,1]],1,{}],["aspect",[9,3],1,"all"],["premultipliedAlpha",[5],1,false]]],
];
export const OPS = [
  ["createBuffer",[["buffer",[12,0]],["descriptor",[16,4]]]],
  ["createTexture",[["texture",[12,1]],["descriptor",[16,5]]]],
  ["createView",[["view",[12,2]],["texture",[10,2,0]],["descriptor",[16,6]]]],
  ["createSampler",[["sampler",[12,3]],["descriptor",[16,7]]]],
  ["createBindGroupLayout",[["layout",[12,4]],["descriptor",[16,13]]]],
  ["createPipelineLayout",[["layout",[12,5]],["descriptor",[16,14]]]],
  ["createBindGroup",[["group",[12,6]],["descriptor",[16,16]]]],
  ["createShaderModule",[["module",[12,7]],["descriptor",[16,17]]]],
  ["createComputePipeline",[["pipeline",[12,9]],["request",[0]],["descriptor",[16,19]]]],
  ["createRenderPipeline",[["pipeline",[12,8]],["request",[0]],["descriptor",[16,31]]]],
  ["getBindGroupLayout",[["layout",[12,4]],["pipeline",[10,768,0]],["index",[0]]]],
  ["createCommandEncoder",[["encoder",[12,10]],["descriptor",[16,32]]]],
  ["createRenderBundleEncoder",[["encoder",[12,14]],["descriptor",[16,39]]]],
  ["createQuerySet",[["set",[12,16]],["descriptor",[16,41]]]],
  ["destroy",[["object",[10,65539,0]]]],
  ["drop",[["object",[11]]]],
  ["mapAsync",[["buffer",[10,1,0]],["request",[0]],["mode",[0]],["offset",[2]],["size",[13,[2]]]]],
  ["writeMapped",[["buffer",[10,1,0]],["offset",[2]],["data",[8]]]],
  ["unmap",[["buffer",[10,1,0]]]],
  ["beginRenderPass",[["pass",[12,11]],["encoder",[10,1024,0]],["descriptor",[16,37]]]],
  ["beginComputePass",[["pass",[12,12]],["encoder",[10,1024,0]],["descriptor",[16,34]]]],
  ["copyBufferToBuffer",[["encoder",[10,1024,0]],["source",[10,1,0]],["sourceOffset",[2]],["destination",[10,1,0]],["destinationOffset",[2]],["size",[13,[2]]]]],
  ["copyBufferToTexture",[["encoder",[10,1024,0]],["source",[16,43]],["destination",[16,44]],["size",[17,0,[16,0]]]]],
  ["copyTextureToBuffer",[["encoder",[10,1024,0]],["source",[16,44]],["destination",[16,43]],["size",[17,0,[16,0]]]]],
  ["copyTextureToTexture",[["encoder",[10,1024,0]],["source",[16,44]],["destination",[16,44]],["size",[17,0,[16,0]]]]],
  ["clearBuffer",[["encoder",[10,1024,0]],["buffer",[10,1,0]],["offset",[2]],["size",[13,[2]]]]],
  ["resolveQuerySet",[["encoder",[10,1024,0]],["set",[10,65536,0]],["first",[0]],["count",[0]],["destination",[10,1,0]],["destinationOffset",[2]]]],
  ["finish",[["buffer",[12,13]],["encoder",[10,1024,0]],["descriptor",[16,38]]]],
  ["pushDebugGroup",[["encoder",[10,23552,0]],["label",[7]]]],
  ["popDebugGroup",[["encoder",[10,23552,0]]]],
  ["insertDebugMarker",[["encoder",[10,23552,0]],["label",[7]]]],
  ["setPipeline",[["pass",[10,18432,0]],["pipeline",[10,256,0]]]],
  ["setBindGroup",[["pass",[10,22528,0]],["index",[0]],["group",[10,64,1]],["offsets",[14,[0]]]]],
  ["setVertexBuffer",[["pass",[10,18432,0]],["slot",[0]],["buffer",[10,1,1]],["offset",[2]],["size",[13,[2]]]]],
  ["setIndexBuffer",[["pass",[10,18432,0]],["buffer",[10,1,0]],["format",[9,15]],["offset",[2]],["size",[13,[2]]]]],
  ["draw",[["pass",[10,18432,0]],["vertexCount",[0]],["instanceCount",[0]],["firstVertex",[0]],["firstInstance",[0]]]],
  ["drawIndexed",[["pass",[10,18432,0]],["indexCount",[0]],["instanceCount",[0]],["firstIndex",[0]],["baseVertex",[1]],["firstInstance",[0]]]],
  ["drawIndirect",[["pass",[10,18432,0]],["buffer",[10,1,0]],["offset",[2]]]],
  ["drawIndexedIndirect",[["pass",[10,18432,0]],["buffer",[10,1,0]],["offset",[2]]]],
  ["setViewport",[["pass",[10,2048,0]],["x",[3]],["y",[3]],["width",[3]],["height",[3]],["minDepth",[3]],["maxDepth",[3]]]],
  ["setScissorRect",[["pass",[10,2048,0]],["x",[0]],["y",[0]],["width",[0]],["height",[0]]]],
  ["setBlendConstant",[["pass",[10,2048,0]],["color",[17,2,[16,2]]]]],
  ["setStencilReference",[["pass",[10,2048,0]],["reference",[0]]]],
  ["beginOcclusionQuery",[["pass",[10,2048,0]],["index",[0]]]],
  ["endOcclusionQuery",[["pass",[10,2048,0]]]],
  ["executeBundles",[["pass",[10,2048,0]],["bundles",[14,[10,32768,0]]]]],
  ["setComputePipeline",[["pass",[10,4096,0]],["pipeline",[10,512,0]]]],
  ["dispatchWorkgroups",[["pass",[10,4096,0]],["x",[0]],["y",[0]],["z",[0]]]],
  ["dispatchWorkgroupsIndirect",[["pass",[10,4096,0]],["buffer",[10,1,0]],["offset",[2]]]],
  ["end",[["pass",[10,6144,0]]]],
  ["finishBundle",[["bundle",[12,15]],["encoder",[10,16384,0]],["descriptor",[16,40]]]],
  ["submit",[["buffers",[14,[10,8192,0]]]]],
  ["writeBuffer",[["buffer",[10,1,0]],["offset",[2]],["data",[8]]]],
  ["writeTexture",[["destination",[16,44]],["data",[8]],["layout",[16,42]],["size",[17,0,[16,0]]]]],
  ["copyExternalImageToTexture",[["bitmap",[0]],["sourceX",[0]],["sourceY",[0]],["flipY",[5]],["destination",[16,45]],["size",[17,0,[16,0]]]]],
  ["onSubmittedWorkDone",[["request",[0]]]],
  ["pushErrorScope",[["filter",[9,24]]]],
  ["popErrorScope",[["request",[0]]]],
  ["getCompilationInfo",[["module",[10,128,0]],["request",[0]]]],
];
export const OP = Object.freeze({ createBuffer: 1, createTexture: 2, createView: 3, createSampler: 4, createBindGroupLayout: 5, createPipelineLayout: 6, createBindGroup: 7, createShaderModule: 8, createComputePipeline: 9, createRenderPipeline: 10, getBindGroupLayout: 11, createCommandEncoder: 12, createRenderBundleEncoder: 13, createQuerySet: 14, destroy: 15, drop: 16, mapAsync: 17, writeMapped: 18, unmap: 19, beginRenderPass: 20, beginComputePass: 21, copyBufferToBuffer: 22, copyBufferToTexture: 23, copyTextureToBuffer: 24, copyTextureToTexture: 25, clearBuffer: 26, resolveQuerySet: 27, finish: 28, pushDebugGroup: 29, popDebugGroup: 30, insertDebugMarker: 31, setPipeline: 32, setBindGroup: 33, setVertexBuffer: 34, setIndexBuffer: 35, draw: 36, drawIndexed: 37, drawIndirect: 38, drawIndexedIndirect: 39, setViewport: 40, setScissorRect: 41, setBlendConstant: 42, setStencilReference: 43, beginOcclusionQuery: 44, endOcclusionQuery: 45, executeBundles: 46, setComputePipeline: 47, dispatchWorkgroups: 48, dispatchWorkgroupsIndirect: 49, end: 50, finishBundle: 51, submit: 52, writeBuffer: 53, writeTexture: 54, copyExternalImageToTexture: 55, onSubmittedWorkDone: 56, pushErrorScope: 57, popErrorScope: 58, getCompilationInfo: 59 });

const TY0 = [16,4];
const TY1 = [16,5];
const TY2 = [16,6];
const TY3 = [16,7];
const TY4 = [16,13];
const TY5 = [16,14];
const TY6 = [16,16];
const TY7 = [16,17];
const TY8 = [16,19];
const TY9 = [16,31];
const TY10 = [16,32];
const TY11 = [16,39];
const TY12 = [16,41];
const TY13 = [16,37];
const TY14 = [16,34];
const TY15 = [16,43];
const TY16 = [16,44];
const TY17 = [17,0,[16,0]];
const TY18 = [16,38];
const TY19 = [17,2,[16,2]];
const TY20 = [14,[10,32768,0]];
const TY21 = [16,40];
const TY22 = [14,[10,8192,0]];
const TY23 = [16,42];
const TY24 = [16,45];
/** `createBuffer` (1). */
export function createBuffer(s, buffer, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = buffer;
    s.length = n; s.value(TY0, descriptor, "createBuffer: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 1);
}
/** `createTexture` (2). */
export function createTexture(s, texture, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = texture;
    s.length = n; s.value(TY1, descriptor, "createTexture: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 2);
}
/** `createView` (3). */
export function createView(s, view, texture, descriptor, ctx) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = view;
    a[n++] = texture;
    s.length = n; s.value(TY2, descriptor, "createView: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 3);
}
/** `createSampler` (4). */
export function createSampler(s, sampler, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = sampler;
    s.length = n; s.value(TY3, descriptor, "createSampler: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 4);
}
/** `createBindGroupLayout` (5). */
export function createBindGroupLayout(s, layout, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = layout;
    s.length = n; s.value(TY4, descriptor, "createBindGroupLayout: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 5);
}
/** `createPipelineLayout` (6). */
export function createPipelineLayout(s, layout, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = layout;
    s.length = n; s.value(TY5, descriptor, "createPipelineLayout: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 6);
}
/** `createBindGroup` (7). */
export function createBindGroup(s, group, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = group;
    s.length = n; s.value(TY6, descriptor, "createBindGroup: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 7);
}
/** `createShaderModule` (8). */
export function createShaderModule(s, module, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = module;
    s.length = n; s.value(TY7, descriptor, "createShaderModule: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 8);
}
/** `createComputePipeline` (9). */
export function createComputePipeline(s, pipeline, request, descriptor, ctx) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = pipeline;
    a[n++] = typeof request === 'number' && (request >>> 0) === request ? request : u32(request, "createComputePipeline: request");
    s.length = n; s.value(TY8, descriptor, "createComputePipeline: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 9);
}
/** `createRenderPipeline` (10). */
export function createRenderPipeline(s, pipeline, request, descriptor, ctx) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = pipeline;
    a[n++] = typeof request === 'number' && (request >>> 0) === request ? request : u32(request, "createRenderPipeline: request");
    s.length = n; s.value(TY9, descriptor, "createRenderPipeline: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 10);
}
/** `getBindGroupLayout` (11). */
export function getBindGroupLayout(s, layout, pipeline, index) {
  const MOST = 4, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = layout;
  a[n++] = pipeline;
  a[n++] = typeof index === 'number' && (index >>> 0) === index ? index : u32(index, "getBindGroupLayout: index");
  a[start] = 11 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `createCommandEncoder` (12). */
export function createCommandEncoder(s, encoder, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = encoder;
    s.length = n; s.value(TY10, descriptor, "createCommandEncoder: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 12);
}
/** `createRenderBundleEncoder` (13). */
export function createRenderBundleEncoder(s, encoder, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = encoder;
    s.length = n; s.value(TY11, descriptor, "createRenderBundleEncoder: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 13);
}
/** `createQuerySet` (14). */
export function createQuerySet(s, set, descriptor, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = set;
    s.length = n; s.value(TY12, descriptor, "createQuerySet: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 14);
}
/** `destroy` (15). */
export function destroy(s, object) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = object;
  a[start] = 15 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `drop` (16). */
export function drop(s, object) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = object;
  a[start] = 16 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `mapAsync` (17). */
export function mapAsync(s, buffer, request, mode, offset, size) {
  const MOST = 9, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = buffer;
  a[n++] = typeof request === 'number' && (request >>> 0) === request ? request : u32(request, "mapAsync: request");
  a[n++] = typeof mode === 'number' && (mode >>> 0) === mode ? mode : u32(mode, "mapAsync: mode");
  { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "mapAsync: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  if (size === undefined) a[n++] = 0; else { a[n++] = 1; { const v = typeof size === 'number' && (size >>> 0) === size ? size : u64(size, "mapAsync: size"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; } }
  a[start] = 17 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `writeMapped` (18). */
export function writeMapped(s, buffer, offset, data) {
  const MOST = 6, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = buffer;
    { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "writeMapped: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
    s.length = n; s.bytes(data, "writeMapped: data"); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 18);
}
/** `unmap` (19). */
export function unmap(s, buffer) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = buffer;
  a[start] = 19 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `beginRenderPass` (20). */
export function beginRenderPass(s, pass, encoder, descriptor, ctx) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = pass;
    a[n++] = encoder;
    s.length = n; s.value(TY13, descriptor, "beginRenderPass: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 20);
}
/** `beginComputePass` (21). */
export function beginComputePass(s, pass, encoder, descriptor, ctx) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = pass;
    a[n++] = encoder;
    s.length = n; s.value(TY14, descriptor, "beginComputePass: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 21);
}
/** `copyBufferToBuffer` (22). */
export function copyBufferToBuffer(s, encoder, source, sourceOffset, destination, destinationOffset, size) {
  const MOST = 11, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = encoder;
  a[n++] = source;
  { const v = typeof sourceOffset === 'number' && (sourceOffset >>> 0) === sourceOffset ? sourceOffset : u64(sourceOffset, "copyBufferToBuffer: sourceOffset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  a[n++] = destination;
  { const v = typeof destinationOffset === 'number' && (destinationOffset >>> 0) === destinationOffset ? destinationOffset : u64(destinationOffset, "copyBufferToBuffer: destinationOffset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  if (size === undefined) a[n++] = 0; else { a[n++] = 1; { const v = typeof size === 'number' && (size >>> 0) === size ? size : u64(size, "copyBufferToBuffer: size"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; } }
  a[start] = 22 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `copyBufferToTexture` (23). */
export function copyBufferToTexture(s, encoder, source, destination, size, ctx) {
  const MOST = 5, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = encoder;
    s.length = n; s.value(TY15, source, "copyBufferToTexture: source", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY16, destination, "copyBufferToTexture: destination", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY17, size, "copyBufferToTexture: size", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 23);
}
/** `copyTextureToBuffer` (24). */
export function copyTextureToBuffer(s, encoder, source, destination, size, ctx) {
  const MOST = 5, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = encoder;
    s.length = n; s.value(TY16, source, "copyTextureToBuffer: source", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY15, destination, "copyTextureToBuffer: destination", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY17, size, "copyTextureToBuffer: size", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 24);
}
/** `copyTextureToTexture` (25). */
export function copyTextureToTexture(s, encoder, source, destination, size, ctx) {
  const MOST = 5, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = encoder;
    s.length = n; s.value(TY16, source, "copyTextureToTexture: source", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY16, destination, "copyTextureToTexture: destination", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY17, size, "copyTextureToTexture: size", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 25);
}
/** `clearBuffer` (26). */
export function clearBuffer(s, encoder, buffer, offset, size) {
  const MOST = 8, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = encoder;
  a[n++] = buffer;
  { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "clearBuffer: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  if (size === undefined) a[n++] = 0; else { a[n++] = 1; { const v = typeof size === 'number' && (size >>> 0) === size ? size : u64(size, "clearBuffer: size"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; } }
  a[start] = 26 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `resolveQuerySet` (27). */
export function resolveQuerySet(s, encoder, set, first, count, destination, destinationOffset) {
  const MOST = 8, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = encoder;
  a[n++] = set;
  a[n++] = typeof first === 'number' && (first >>> 0) === first ? first : u32(first, "resolveQuerySet: first");
  a[n++] = typeof count === 'number' && (count >>> 0) === count ? count : u32(count, "resolveQuerySet: count");
  a[n++] = destination;
  { const v = typeof destinationOffset === 'number' && (destinationOffset >>> 0) === destinationOffset ? destinationOffset : u64(destinationOffset, "resolveQuerySet: destinationOffset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  a[start] = 27 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `finish` (28). */
export function finish(s, buffer, encoder, descriptor, ctx) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = buffer;
    a[n++] = encoder;
    s.length = n; s.value(TY18, descriptor, "finish: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 28);
}
/** `pushDebugGroup` (29). */
export function pushDebugGroup(s, encoder, label) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = encoder;
    s.length = n; s.str(string(label, "pushDebugGroup: label")); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 29);
}
/** `popDebugGroup` (30). */
export function popDebugGroup(s, encoder) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = encoder;
  a[start] = 30 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `insertDebugMarker` (31). */
export function insertDebugMarker(s, encoder, label) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = encoder;
    s.length = n; s.str(string(label, "insertDebugMarker: label")); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 31);
}
/** `setPipeline` (32). */
export function setPipeline(s, pass, pipeline) {
  const MOST = 3, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = pipeline;
  a[start] = 32 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `setBindGroup` (33). */
export function setBindGroup(s, pass, index, group, offsets) {
  const MOST = 5, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  let a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof index === 'number' && (index >>> 0) === index ? index : u32(index, "setBindGroup: index");
  a[n++] = group;
  { const list = offsets, count = list.length >>> 0; if (n + count + MOST > s.capacity) { const at = s.length; s.length = n; s.reserve(count + MOST); s.length = at; a = s.words; } a[n++] = count; for (let i = 0; i < count; i++) a[n++] = u32(list[i], "setBindGroup: offsets"); }
  a[start] = 33 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `setVertexBuffer` (34). */
export function setVertexBuffer(s, pass, slot, buffer, offset, size) {
  const MOST = 9, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof slot === 'number' && (slot >>> 0) === slot ? slot : u32(slot, "setVertexBuffer: slot");
  a[n++] = buffer;
  { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "setVertexBuffer: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  if (size === undefined) a[n++] = 0; else { a[n++] = 1; { const v = typeof size === 'number' && (size >>> 0) === size ? size : u64(size, "setVertexBuffer: size"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; } }
  a[start] = 34 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `setIndexBuffer` (35). */
export function setIndexBuffer(s, pass, buffer, format, offset, size) {
  const MOST = 9, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = buffer;
  a[n++] = enumIndex(ENUM_INDEX[15], format, "setIndexBuffer: format");
  { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "setIndexBuffer: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  if (size === undefined) a[n++] = 0; else { a[n++] = 1; { const v = typeof size === 'number' && (size >>> 0) === size ? size : u64(size, "setIndexBuffer: size"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; } }
  a[start] = 35 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `draw` (36). */
export function draw(s, pass, vertexCount, instanceCount, firstVertex, firstInstance) {
  const MOST = 6, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof vertexCount === 'number' && (vertexCount >>> 0) === vertexCount ? vertexCount : u32(vertexCount, "draw: vertexCount");
  a[n++] = typeof instanceCount === 'number' && (instanceCount >>> 0) === instanceCount ? instanceCount : u32(instanceCount, "draw: instanceCount");
  a[n++] = typeof firstVertex === 'number' && (firstVertex >>> 0) === firstVertex ? firstVertex : u32(firstVertex, "draw: firstVertex");
  a[n++] = typeof firstInstance === 'number' && (firstInstance >>> 0) === firstInstance ? firstInstance : u32(firstInstance, "draw: firstInstance");
  a[start] = 36 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `drawIndexed` (37). */
export function drawIndexed(s, pass, indexCount, instanceCount, firstIndex, baseVertex, firstInstance) {
  const MOST = 7, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof indexCount === 'number' && (indexCount >>> 0) === indexCount ? indexCount : u32(indexCount, "drawIndexed: indexCount");
  a[n++] = typeof instanceCount === 'number' && (instanceCount >>> 0) === instanceCount ? instanceCount : u32(instanceCount, "drawIndexed: instanceCount");
  a[n++] = typeof firstIndex === 'number' && (firstIndex >>> 0) === firstIndex ? firstIndex : u32(firstIndex, "drawIndexed: firstIndex");
  a[n++] = typeof baseVertex === 'number' && (baseVertex | 0) === baseVertex ? baseVertex : i32(baseVertex, "drawIndexed: baseVertex");
  a[n++] = typeof firstInstance === 'number' && (firstInstance >>> 0) === firstInstance ? firstInstance : u32(firstInstance, "drawIndexed: firstInstance");
  a[start] = 37 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `drawIndirect` (38). */
export function drawIndirect(s, pass, buffer, offset) {
  const MOST = 5, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = buffer;
  { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "drawIndirect: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  a[start] = 38 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `drawIndexedIndirect` (39). */
export function drawIndexedIndirect(s, pass, buffer, offset) {
  const MOST = 5, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = buffer;
  { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "drawIndexedIndirect: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  a[start] = 39 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `setViewport` (40). */
export function setViewport(s, pass, x, y, width, height, minDepth, maxDepth) {
  const MOST = 8, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  s.f32[n++] = float(x, "setViewport: x");
  s.f32[n++] = float(y, "setViewport: y");
  s.f32[n++] = float(width, "setViewport: width");
  s.f32[n++] = float(height, "setViewport: height");
  s.f32[n++] = float(minDepth, "setViewport: minDepth");
  s.f32[n++] = float(maxDepth, "setViewport: maxDepth");
  a[start] = 40 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `setScissorRect` (41). */
export function setScissorRect(s, pass, x, y, width, height) {
  const MOST = 6, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof x === 'number' && (x >>> 0) === x ? x : u32(x, "setScissorRect: x");
  a[n++] = typeof y === 'number' && (y >>> 0) === y ? y : u32(y, "setScissorRect: y");
  a[n++] = typeof width === 'number' && (width >>> 0) === width ? width : u32(width, "setScissorRect: width");
  a[n++] = typeof height === 'number' && (height >>> 0) === height ? height : u32(height, "setScissorRect: height");
  a[start] = 41 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `setBlendConstant` (42). */
export function setBlendConstant(s, pass, color, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = pass;
    s.length = n; s.value(TY19, color, "setBlendConstant: color", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 42);
}
/** `setStencilReference` (43). */
export function setStencilReference(s, pass, reference) {
  const MOST = 3, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof reference === 'number' && (reference >>> 0) === reference ? reference : u32(reference, "setStencilReference: reference");
  a[start] = 43 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `beginOcclusionQuery` (44). */
export function beginOcclusionQuery(s, pass, index) {
  const MOST = 3, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof index === 'number' && (index >>> 0) === index ? index : u32(index, "beginOcclusionQuery: index");
  a[start] = 44 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `endOcclusionQuery` (45). */
export function endOcclusionQuery(s, pass) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[start] = 45 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `executeBundles` (46). */
export function executeBundles(s, pass, bundles, ctx) {
  const MOST = 3, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = pass;
    s.length = n; s.value(TY20, bundles, "executeBundles: bundles", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 46);
}
/** `setComputePipeline` (47). */
export function setComputePipeline(s, pass, pipeline) {
  const MOST = 3, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = pipeline;
  a[start] = 47 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `dispatchWorkgroups` (48). */
export function dispatchWorkgroups(s, pass, x, y, z) {
  const MOST = 5, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = typeof x === 'number' && (x >>> 0) === x ? x : u32(x, "dispatchWorkgroups: x");
  a[n++] = typeof y === 'number' && (y >>> 0) === y ? y : u32(y, "dispatchWorkgroups: y");
  a[n++] = typeof z === 'number' && (z >>> 0) === z ? z : u32(z, "dispatchWorkgroups: z");
  a[start] = 48 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `dispatchWorkgroupsIndirect` (49). */
export function dispatchWorkgroupsIndirect(s, pass, buffer, offset) {
  const MOST = 5, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[n++] = buffer;
  { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "dispatchWorkgroupsIndirect: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
  a[start] = 49 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `end` (50). */
export function end(s, pass) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = pass;
  a[start] = 50 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `finishBundle` (51). */
export function finishBundle(s, bundle, encoder, descriptor, ctx) {
  const MOST = 4, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = bundle;
    a[n++] = encoder;
    s.length = n; s.value(TY21, descriptor, "finishBundle: descriptor", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 51);
}
/** `submit` (52). */
export function submit(s, buffers, ctx) {
  const MOST = 2, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    s.length = n; s.value(TY22, buffers, "submit: buffers", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 52);
}
/** `writeBuffer` (53). */
export function writeBuffer(s, buffer, offset, data) {
  const MOST = 6, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = buffer;
    { const v = typeof offset === 'number' && (offset >>> 0) === offset ? offset : u64(offset, "writeBuffer: offset"); a[n++] = v >>> 0; a[n++] = (v / 4294967296) >>> 0; }
    s.length = n; s.bytes(data, "writeBuffer: data"); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 53);
}
/** `writeTexture` (54). */
export function writeTexture(s, destination, data, layout, size, ctx) {
  const MOST = 6, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    s.length = n; s.value(TY16, destination, "writeTexture: destination", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.bytes(data, "writeTexture: data"); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY23, layout, "writeTexture: layout", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY17, size, "writeTexture: size", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 54);
}
/** `copyExternalImageToTexture` (55). */
export function copyExternalImageToTexture(s, bitmap, sourceX, sourceY, flipY, destination, size, ctx) {
  const MOST = 7, start = s.begin(MOST);
  let a = s.words, n = start + 1;
  try {
    a[n++] = typeof bitmap === 'number' && (bitmap >>> 0) === bitmap ? bitmap : u32(bitmap, "copyExternalImageToTexture: bitmap");
    a[n++] = typeof sourceX === 'number' && (sourceX >>> 0) === sourceX ? sourceX : u32(sourceX, "copyExternalImageToTexture: sourceX");
    a[n++] = typeof sourceY === 'number' && (sourceY >>> 0) === sourceY ? sourceY : u32(sourceY, "copyExternalImageToTexture: sourceY");
    a[n++] = flipY ? 1 : 0;
    s.length = n; s.value(TY24, destination, "copyExternalImageToTexture: destination", ctx); n = s.length; s.reserve(MOST); a = s.words;
    s.length = n; s.value(TY17, size, "copyExternalImageToTexture: size", ctx); n = s.length; s.reserve(MOST); a = s.words;
  } catch (error) { s.rollback(start); throw error; }
  s.end(start, n, 55);
}
/** `onSubmittedWorkDone` (56). */
export function onSubmittedWorkDone(s, request) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = typeof request === 'number' && (request >>> 0) === request ? request : u32(request, "onSubmittedWorkDone: request");
  a[start] = 56 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `pushErrorScope` (57). */
export function pushErrorScope(s, filter) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = enumIndex(ENUM_INDEX[24], filter, "pushErrorScope: filter");
  a[start] = 57 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `popErrorScope` (58). */
export function popErrorScope(s, request) {
  const MOST = 2, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = typeof request === 'number' && (request >>> 0) === request ? request : u32(request, "popErrorScope: request");
  a[start] = 58 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
/** `getCompilationInfo` (59). */
export function getCompilationInfo(s, module, request) {
  const MOST = 3, start = s.length;
  if (start + MOST > s.capacity) s.reserve(MOST);
  const a = s.words;
  let n = start + 1;
  a[n++] = module;
  a[n++] = typeof request === 'number' && (request >>> 0) === request ? request : u32(request, "getCompilationInfo: request");
  a[start] = 59 | ((n - start) << 10);
  s.length = n;
  if (start === 0) s.onFirst?.();
}
