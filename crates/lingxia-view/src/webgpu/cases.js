// Generated from contracts/view/webgpu-stream.json; do not edit.
(() => {
  var __defProp = Object.defineProperty;
  var __export = (target, all) => {
    for (var name in all)
      __defProp(target, name, { get: all[name], enumerable: true });
  };

  // src/runtime/webgpu/generated/stream.js
  var stream_exports = {};
  __export(stream_exports, {
    DICTS: () => DICTS,
    ENUMS: () => ENUMS,
    ENUM_INDEX: () => ENUM_INDEX,
    ENUM_NAMES: () => ENUM_NAMES,
    KIND: () => KIND,
    KINDS: () => KINDS,
    OP: () => OP,
    OPS: () => OPS,
    OP_BITS: () => OP_BITS,
    T: () => T,
    UNIONS: () => UNIONS,
    beginComputePass: () => beginComputePass,
    beginOcclusionQuery: () => beginOcclusionQuery,
    beginRenderPass: () => beginRenderPass,
    clearBuffer: () => clearBuffer,
    copyBufferToBuffer: () => copyBufferToBuffer,
    copyBufferToTexture: () => copyBufferToTexture,
    copyExternalImageToTexture: () => copyExternalImageToTexture,
    copyTextureToBuffer: () => copyTextureToBuffer,
    copyTextureToTexture: () => copyTextureToTexture,
    createBindGroup: () => createBindGroup,
    createBindGroupLayout: () => createBindGroupLayout,
    createBuffer: () => createBuffer,
    createCommandEncoder: () => createCommandEncoder,
    createComputePipeline: () => createComputePipeline,
    createPipelineLayout: () => createPipelineLayout,
    createQuerySet: () => createQuerySet,
    createRenderBundleEncoder: () => createRenderBundleEncoder,
    createRenderPipeline: () => createRenderPipeline,
    createSampler: () => createSampler,
    createShaderModule: () => createShaderModule,
    createTexture: () => createTexture,
    createView: () => createView,
    destroy: () => destroy,
    dispatchWorkgroups: () => dispatchWorkgroups,
    dispatchWorkgroupsIndirect: () => dispatchWorkgroupsIndirect,
    draw: () => draw,
    drawIndexed: () => drawIndexed,
    drawIndexedIndirect: () => drawIndexedIndirect,
    drawIndirect: () => drawIndirect,
    drop: () => drop,
    end: () => end,
    endOcclusionQuery: () => endOcclusionQuery,
    executeBundles: () => executeBundles,
    finish: () => finish,
    finishBundle: () => finishBundle,
    getBindGroupLayout: () => getBindGroupLayout,
    getCompilationInfo: () => getCompilationInfo,
    insertDebugMarker: () => insertDebugMarker,
    mapAsync: () => mapAsync,
    onSubmittedWorkDone: () => onSubmittedWorkDone,
    popDebugGroup: () => popDebugGroup,
    popErrorScope: () => popErrorScope,
    pushDebugGroup: () => pushDebugGroup,
    pushErrorScope: () => pushErrorScope,
    resolveQuerySet: () => resolveQuerySet,
    setBindGroup: () => setBindGroup,
    setBlendConstant: () => setBlendConstant,
    setComputePipeline: () => setComputePipeline,
    setIndexBuffer: () => setIndexBuffer,
    setPipeline: () => setPipeline,
    setScissorRect: () => setScissorRect,
    setStencilReference: () => setStencilReference,
    setVertexBuffer: () => setVertexBuffer,
    setViewport: () => setViewport,
    submit: () => submit,
    unmap: () => unmap,
    writeBuffer: () => writeBuffer,
    writeMapped: () => writeMapped,
    writeTexture: () => writeTexture
  });

  // src/runtime/events.js
  var named = (name, message) => {
    if (typeof globalThis.DOMException === "function") return new globalThis.DOMException(message, name);
    const error = Error(message);
    error.name = name;
    return error;
  };
  var warn = (message) => globalThis.__lingxiaWarn?.(`VIEW_HANDLER: ${message}`);
  var legacyCodes = {
    IndexSizeError: 1,
    HierarchyRequestError: 3,
    WrongDocumentError: 4,
    InvalidCharacterError: 5,
    NoModificationAllowedError: 7,
    NotFoundError: 8,
    NotSupportedError: 9,
    InvalidStateError: 11,
    SyntaxError: 12,
    InvalidModificationError: 13,
    NamespaceError: 14,
    InvalidAccessError: 15,
    TypeMismatchError: 17,
    SecurityError: 18,
    NetworkError: 19,
    AbortError: 20,
    URLMismatchError: 21,
    QuotaExceededError: 22,
    TimeoutError: 23,
    InvalidNodeTypeError: 24,
    DataCloneError: 25
  };
  var FallbackDOMException = class extends Error {
    constructor(message = "", name = "Error") {
      super(String(message));
      Object.defineProperty(this, "name", { value: String(name), configurable: true, writable: true });
    }
    get code() {
      return legacyCodes[this.name] ?? 0;
    }
  };
  var eventSlots = /* @__PURE__ */ new WeakMap();
  var FallbackEvent = class {
    constructor(type, init) {
      if (arguments.length === 0) throw TypeError("Event: the 'type' argument is required");
      const options = init ?? {};
      eventSlots.set(this, { target: null, currentTarget: null, canceled: false, stop: false, phase: 0 });
      Object.defineProperties(this, {
        type: { value: String(type), enumerable: true },
        bubbles: { value: !!options.bubbles, enumerable: true },
        cancelable: { value: !!options.cancelable, enumerable: true },
        composed: { value: !!options.composed, enumerable: true },
        timeStamp: { value: globalThis.performance?.now?.() ?? Date.now(), enumerable: true },
        isTrusted: { value: false, enumerable: true }
      });
    }
    get target() {
      return eventSlots.get(this)?.target ?? null;
    }
    get srcElement() {
      return this.target;
    }
    get currentTarget() {
      return eventSlots.get(this)?.currentTarget ?? null;
    }
    get eventPhase() {
      return eventSlots.get(this)?.phase ?? 0;
    }
    get defaultPrevented() {
      return !!eventSlots.get(this)?.canceled;
    }
    get returnValue() {
      return !this.defaultPrevented;
    }
    preventDefault() {
      const own = eventSlots.get(this);
      if (own && this.cancelable) own.canceled = true;
    }
    stopPropagation() {
    }
    stopImmediatePropagation() {
      const own = eventSlots.get(this);
      if (own) own.stop = true;
    }
    composedPath() {
      return this.currentTarget ? [this.currentTarget] : [];
    }
  };
  FallbackEvent.NONE = 0;
  FallbackEvent.CAPTURING_PHASE = 1;
  FallbackEvent.AT_TARGET = 2;
  FallbackEvent.BUBBLING_PHASE = 3;
  var listenerSlots = /* @__PURE__ */ new WeakMap();
  var listenersOf = (target) => {
    let own = listenerSlots.get(target);
    if (!own) listenerSlots.set(target, own = []);
    return own;
  };
  var captureOf = (options) => typeof options === "boolean" ? options : !!options?.capture;
  var FallbackEventTarget = class {
    addEventListener(type, callback, options) {
      if (callback == null) return;
      const settings = typeof options === "object" && options !== null ? options : {};
      if (settings.signal?.aborted) return;
      const own = listenersOf(this);
      type = String(type);
      const capture = captureOf(options);
      if (own.some((e) => e.type === type && e.callback === callback && e.capture === capture)) return;
      const entry = { type, callback, capture, once: !!settings.once, removed: false };
      own.push(entry);
      settings.signal?.addEventListener?.("abort", () => this.removeEventListener(type, callback, options));
    }
    removeEventListener(type, callback, options) {
      const own = listenersOf(this);
      type = String(type);
      const capture = captureOf(options);
      const at = own.findIndex((e) => e.type === type && e.callback === callback && e.capture === capture);
      if (at >= 0) {
        own[at].removed = true;
        own.splice(at, 1);
      }
    }
    dispatchEvent(event) {
      const slot = eventSlots.get(event);
      if (!slot) throw TypeError("dispatchEvent: the argument is not an Event");
      if (slot.phase !== 0) throw named("InvalidStateError", "The event is already being dispatched");
      Object.assign(slot, { target: this, currentTarget: this, phase: 2, stop: false });
      for (const entry of listenersOf(this).slice()) {
        if (entry.removed || entry.type !== event.type) continue;
        if (entry.once) this.removeEventListener(entry.type, entry.callback, entry.capture);
        const fn = entry.callback;
        try {
          if (typeof fn === "function") fn.call(this, event);
          else if (typeof fn?.handleEvent === "function") fn.handleEvent(event);
        } catch (error) {
          warn(`a ${event.type} listener threw: ${error?.stack ?? error}`);
        }
        if (slot.stop) break;
      }
      Object.assign(slot, { currentTarget: null, phase: 0 });
      return !slot.canceled;
    }
  };
  var native = typeof globalThis.EventTarget === "function" && typeof globalThis.Event === "function";
  var TargetClass = native ? globalThis.EventTarget : FallbackEventTarget;
  var EventClass = native ? globalThis.Event : FallbackEvent;
  var DOMExceptionClass = typeof globalThis.DOMException === "function" ? globalThis.DOMException : FallbackDOMException;

  // src/runtime/webgpu/idl.js
  var MAX_SAFE = 2 ** 53 - 1;
  var MAX_U64 = 2 ** 64 - 2 ** 11;
  var FLT_MAX = 34028234663852886e22;
  var typeError = (message) => TypeError(message);
  function number(value, what) {
    if (typeof value === "bigint" || typeof value === "symbol") throw typeError(`${what}: ${typeof value} is not a number`);
    return Number(value);
  }
  function enforceRange(value, min, max, what) {
    let x = number(value, what);
    if (!Number.isFinite(x)) throw typeError(`${what}: ${x} is not a finite number`);
    x = Math.trunc(x);
    if (x < min || x > max) throw typeError(`${what}: ${x} is outside ${min}\u2026${max}`);
    return x === 0 ? 0 : x;
  }
  var u32 = (value, what) => typeof value === "number" && value >>> 0 === value ? value : enforceRange(value, 0, 4294967295, what);
  var i32 = (value, what) => typeof value === "number" && (value | 0) === value ? value : enforceRange(value, -2147483648, 2147483647, what);
  var u64 = (value, what) => typeof value === "number" && value >>> 0 === value ? value : enforceRange(value, 0, MAX_U64, what);
  function double(value, what) {
    const x = typeof value === "number" ? value : number(value, what);
    if (!Number.isFinite(x)) throw typeError(`${what}: ${x} is not a finite number`);
    return x;
  }
  function float(value, what) {
    const x = double(value, what);
    if (Math.abs(x) > FLT_MAX && !Number.isFinite(Math.fround(x))) throw typeError(`${what}: ${x} is outside the float range`);
    return x;
  }
  function string(value, what) {
    if (typeof value === "string") return value;
    if (typeof value === "symbol") throw typeError(`${what}: a Symbol is not a string`);
    return String(value);
  }
  var EMPTY = Object.freeze({});

  // src/runtime/webgpu/encode-support.js
  var F64 = new Float64Array(1);
  var F64W = new Uint32Array(F64.buffer);
  function enumIndex(table, value, what) {
    const index = table.get(value);
    if (index !== void 0) return index;
    const converted = string(value, what);
    const again = table.get(converted);
    if (again === void 0) throw typeError(`${what}: '${converted}' is not a valid value`);
    return again;
  }
  function clampU16(value) {
    const x = Number(value);
    if (Number.isNaN(x)) return 0;
    const clamped = Math.min(Math.max(x, 0), 65535);
    const floor = Math.floor(clamped), frac = clamped - floor;
    return frac > 0.5 || frac === 0.5 && floor % 2 === 1 ? floor + 1 : floor;
  }

  // src/runtime/webgpu/generated/stream.js
  var OP_BITS = 10;
  var T = Object.freeze({ "u32": 0, "i32": 1, "u64": 2, "f32": 3, "f64": 4, "bool": 5, "u16c": 6, "str": 7, "bytes": 8, "enum": 9, "id": 10, "anyId": 11, "new": 12, "opt": 13, "list": 14, "record": 15, "dict": 16, "union": 17 });
  var KINDS = Object.freeze(["buffer", "texture", "textureView", "sampler", "bindGroupLayout", "pipelineLayout", "bindGroup", "shaderModule", "renderPipeline", "computePipeline", "commandEncoder", "renderPassEncoder", "computePassEncoder", "commandBuffer", "renderBundleEncoder", "renderBundle", "querySet"]);
  var KIND = Object.freeze({ buffer: 0, texture: 1, textureView: 2, sampler: 3, bindGroupLayout: 4, pipelineLayout: 5, bindGroup: 6, shaderModule: 7, renderPipeline: 8, computePipeline: 9, commandEncoder: 10, renderPassEncoder: 11, computePassEncoder: 12, commandBuffer: 13, renderBundleEncoder: 14, renderBundle: 15, querySet: 16 });
  var UNIONS = Object.freeze(["Extent3D", "Origin3D", "Color", "BindingResource", "Layout"]);
  var ENUM_NAMES = Object.freeze(["GPUTextureFormat", "GPUTextureDimension", "GPUTextureViewDimension", "GPUTextureAspect", "GPUAddressMode", "GPUFilterMode", "GPUMipmapFilterMode", "GPUCompareFunction", "GPUBufferBindingType", "GPUSamplerBindingType", "GPUTextureSampleType", "GPUStorageTextureAccess", "GPUVertexStepMode", "GPUVertexFormat", "GPUPrimitiveTopology", "GPUIndexFormat", "GPUFrontFace", "GPUCullMode", "GPUStencilOperation", "GPUBlendOperation", "GPUBlendFactor", "GPULoadOp", "GPUStoreOp", "GPUQueryType", "GPUErrorFilter"]);
  var ENUMS = [
    ["r8unorm", "r8snorm", "r8uint", "r8sint", "r16unorm", "r16snorm", "r16uint", "r16sint", "r16float", "rg8unorm", "rg8snorm", "rg8uint", "rg8sint", "r32uint", "r32sint", "r32float", "rg16unorm", "rg16snorm", "rg16uint", "rg16sint", "rg16float", "rgba8unorm", "rgba8unorm-srgb", "rgba8snorm", "rgba8uint", "rgba8sint", "bgra8unorm", "bgra8unorm-srgb", "rgb9e5ufloat", "rgb10a2uint", "rgb10a2unorm", "rg11b10ufloat", "rg32uint", "rg32sint", "rg32float", "rgba16unorm", "rgba16snorm", "rgba16uint", "rgba16sint", "rgba16float", "rgba32uint", "rgba32sint", "rgba32float", "stencil8", "depth16unorm", "depth24plus", "depth24plus-stencil8", "depth32float", "depth32float-stencil8", "bc1-rgba-unorm", "bc1-rgba-unorm-srgb", "bc2-rgba-unorm", "bc2-rgba-unorm-srgb", "bc3-rgba-unorm", "bc3-rgba-unorm-srgb", "bc4-r-unorm", "bc4-r-snorm", "bc5-rg-unorm", "bc5-rg-snorm", "bc6h-rgb-ufloat", "bc6h-rgb-float", "bc7-rgba-unorm", "bc7-rgba-unorm-srgb", "etc2-rgb8unorm", "etc2-rgb8unorm-srgb", "etc2-rgb8a1unorm", "etc2-rgb8a1unorm-srgb", "etc2-rgba8unorm", "etc2-rgba8unorm-srgb", "eac-r11unorm", "eac-r11snorm", "eac-rg11unorm", "eac-rg11snorm", "astc-4x4-unorm", "astc-4x4-unorm-srgb", "astc-5x4-unorm", "astc-5x4-unorm-srgb", "astc-5x5-unorm", "astc-5x5-unorm-srgb", "astc-6x5-unorm", "astc-6x5-unorm-srgb", "astc-6x6-unorm", "astc-6x6-unorm-srgb", "astc-8x5-unorm", "astc-8x5-unorm-srgb", "astc-8x6-unorm", "astc-8x6-unorm-srgb", "astc-8x8-unorm", "astc-8x8-unorm-srgb", "astc-10x5-unorm", "astc-10x5-unorm-srgb", "astc-10x6-unorm", "astc-10x6-unorm-srgb", "astc-10x8-unorm", "astc-10x8-unorm-srgb", "astc-10x10-unorm", "astc-10x10-unorm-srgb", "astc-12x10-unorm", "astc-12x10-unorm-srgb", "astc-12x12-unorm", "astc-12x12-unorm-srgb"],
    ["1d", "2d", "3d"],
    ["1d", "2d", "2d-array", "cube", "cube-array", "3d"],
    ["all", "stencil-only", "depth-only"],
    ["clamp-to-edge", "repeat", "mirror-repeat"],
    ["nearest", "linear"],
    ["nearest", "linear"],
    ["never", "less", "equal", "less-equal", "greater", "not-equal", "greater-equal", "always"],
    ["uniform", "storage", "read-only-storage"],
    ["filtering", "non-filtering", "comparison"],
    ["float", "unfilterable-float", "depth", "sint", "uint"],
    ["write-only", "read-only", "read-write"],
    ["vertex", "instance"],
    ["uint8", "uint8x2", "uint8x4", "sint8", "sint8x2", "sint8x4", "unorm8", "unorm8x2", "unorm8x4", "snorm8", "snorm8x2", "snorm8x4", "uint16", "uint16x2", "uint16x4", "sint16", "sint16x2", "sint16x4", "unorm16", "unorm16x2", "unorm16x4", "snorm16", "snorm16x2", "snorm16x4", "float16", "float16x2", "float16x4", "float32", "float32x2", "float32x3", "float32x4", "uint32", "uint32x2", "uint32x3", "uint32x4", "sint32", "sint32x2", "sint32x3", "sint32x4", "unorm10-10-10-2", "unorm8x4-bgra", "snorm10-10-10-2"],
    ["point-list", "line-list", "line-strip", "triangle-list", "triangle-strip"],
    ["uint16", "uint32"],
    ["ccw", "cw"],
    ["none", "front", "back"],
    ["keep", "zero", "replace", "invert", "increment-clamp", "decrement-clamp", "increment-wrap", "decrement-wrap"],
    ["add", "subtract", "reverse-subtract", "min", "max"],
    ["zero", "one", "src", "one-minus-src", "src-alpha", "one-minus-src-alpha", "dst", "one-minus-dst", "dst-alpha", "one-minus-dst-alpha", "src-alpha-saturated", "constant", "one-minus-constant", "src1", "one-minus-src1", "src1-alpha", "one-minus-src1-alpha"],
    ["load", "clear"],
    ["store", "discard"],
    ["occlusion", "timestamp"],
    ["validation", "out-of-memory", "internal"]
  ];
  var ENUM_INDEX = ENUMS.map((values) => new Map(values.map((value, index) => [value, index])));
  var DICTS = [
    ["GPUExtent3DDict", [["width", [0], 0], ["height", [0], 1, 1], ["depthOrArrayLayers", [0], 1, 1]]],
    ["GPUOrigin3DDict", [["x", [0], 1, 0], ["y", [0], 1, 0], ["z", [0], 1, 0]]],
    ["GPUColorDict", [["r", [4], 0], ["g", [4], 0], ["b", [4], 0], ["a", [4], 0]]],
    ["GPUBindingResourceWire", [["resource", [10, 15, 0], 0], ["offset", [2], 1, 0], ["size", [2], 2]]],
    ["GPUBufferDescriptor", [["label", [7], 1, ""], ["size", [2], 0], ["usage", [0], 0], ["mappedAtCreation", [5], 1, false]]],
    ["GPUTextureDescriptor", [["label", [7], 1, ""], ["size", [17, 0, [16, 0]], 0], ["mipLevelCount", [0], 1, 1], ["sampleCount", [0], 1, 1], ["dimension", [9, 1], 1, "2d"], ["format", [9, 0], 0], ["usage", [0], 0], ["viewFormats", [14, [9, 0]], 1, []], ["textureBindingViewDimension", [9, 2], 2]]],
    ["GPUTextureViewDescriptor", [["label", [7], 1, ""], ["format", [9, 0], 2], ["dimension", [9, 2], 2], ["usage", [0], 1, 0], ["aspect", [9, 3], 1, "all"], ["baseMipLevel", [0], 1, 0], ["mipLevelCount", [0], 2], ["baseArrayLayer", [0], 1, 0], ["arrayLayerCount", [0], 2], ["swizzle", [7], 1, "rgba"]]],
    ["GPUSamplerDescriptor", [["label", [7], 1, ""], ["addressModeU", [9, 4], 1, "clamp-to-edge"], ["addressModeV", [9, 4], 1, "clamp-to-edge"], ["addressModeW", [9, 4], 1, "clamp-to-edge"], ["magFilter", [9, 5], 1, "nearest"], ["minFilter", [9, 5], 1, "nearest"], ["mipmapFilter", [9, 6], 1, "nearest"], ["lodMinClamp", [3], 1, 0], ["lodMaxClamp", [3], 1, 32], ["compare", [9, 7], 2], ["maxAnisotropy", [6], 1, 1]]],
    ["GPUBufferBindingLayout", [["type", [9, 8], 1, "uniform"], ["hasDynamicOffset", [5], 1, false], ["minBindingSize", [2], 1, 0]]],
    ["GPUSamplerBindingLayout", [["type", [9, 9], 1, "filtering"]]],
    ["GPUTextureBindingLayout", [["sampleType", [9, 10], 1, "float"], ["viewDimension", [9, 2], 1, "2d"], ["multisampled", [5], 1, false]]],
    ["GPUStorageTextureBindingLayout", [["access", [9, 11], 1, "write-only"], ["format", [9, 0], 0], ["viewDimension", [9, 2], 1, "2d"]]],
    ["GPUBindGroupLayoutEntry", [["binding", [0], 0], ["visibility", [0], 0], ["buffer", [16, 8], 2], ["sampler", [16, 9], 2], ["texture", [16, 10], 2], ["storageTexture", [16, 11], 2]]],
    ["GPUBindGroupLayoutDescriptor", [["label", [7], 1, ""], ["entries", [14, [16, 12]], 0]]],
    ["GPUPipelineLayoutDescriptor", [["label", [7], 1, ""], ["bindGroupLayouts", [14, [10, 16, 1]], 0]]],
    ["GPUBindGroupEntry", [["binding", [0], 0], ["resource", [17, 3, [16, 3]], 0]]],
    ["GPUBindGroupDescriptor", [["label", [7], 1, ""], ["layout", [10, 16, 0], 0], ["entries", [14, [16, 15]], 0]]],
    ["GPUShaderModuleDescriptor", [["label", [7], 1, ""], ["code", [7], 0]]],
    ["GPUProgrammableStage", [["module", [10, 128, 0], 0], ["entryPoint", [7], 2], ["constants", [15, [4]], 1, {}]]],
    ["GPUComputePipelineDescriptor", [["label", [7], 1, ""], ["layout", [17, 4, [10, 32, 1]], 0], ["compute", [16, 18], 0]]],
    ["GPUVertexAttribute", [["format", [9, 13], 0], ["offset", [2], 0], ["shaderLocation", [0], 0]]],
    ["GPUVertexBufferLayout", [["arrayStride", [2], 0], ["stepMode", [9, 12], 1, "vertex"], ["attributes", [14, [16, 20]], 0]]],
    ["GPUVertexState", [["module", [10, 128, 0], 0], ["entryPoint", [7], 2], ["constants", [15, [4]], 1, {}], ["buffers", [14, [13, [16, 21]]], 1, []]]],
    ["GPUPrimitiveState", [["topology", [9, 14], 1, "triangle-list"], ["stripIndexFormat", [9, 15], 2], ["frontFace", [9, 16], 1, "ccw"], ["cullMode", [9, 17], 1, "none"], ["unclippedDepth", [5], 1, false]]],
    ["GPUStencilFaceState", [["compare", [9, 7], 1, "always"], ["failOp", [9, 18], 1, "keep"], ["depthFailOp", [9, 18], 1, "keep"], ["passOp", [9, 18], 1, "keep"]]],
    ["GPUDepthStencilState", [["format", [9, 0], 0], ["depthWriteEnabled", [5], 2], ["depthCompare", [9, 7], 2], ["stencilFront", [16, 24], 1, {}], ["stencilBack", [16, 24], 1, {}], ["stencilReadMask", [0], 1, 4294967295], ["stencilWriteMask", [0], 1, 4294967295], ["depthBias", [1], 1, 0], ["depthBiasSlopeScale", [3], 1, 0], ["depthBiasClamp", [3], 1, 0]]],
    ["GPUMultisampleState", [["count", [0], 1, 1], ["mask", [0], 1, 4294967295], ["alphaToCoverageEnabled", [5], 1, false]]],
    ["GPUBlendComponent", [["operation", [9, 19], 1, "add"], ["srcFactor", [9, 20], 1, "one"], ["dstFactor", [9, 20], 1, "zero"]]],
    ["GPUBlendState", [["color", [16, 27], 0], ["alpha", [16, 27], 0]]],
    ["GPUColorTargetState", [["format", [9, 0], 0], ["blend", [16, 28], 2], ["writeMask", [0], 1, 15]]],
    ["GPUFragmentState", [["module", [10, 128, 0], 0], ["entryPoint", [7], 2], ["constants", [15, [4]], 1, {}], ["targets", [14, [13, [16, 29]]], 0]]],
    ["GPURenderPipelineDescriptor", [["label", [7], 1, ""], ["layout", [17, 4, [10, 32, 1]], 0], ["vertex", [16, 22], 0], ["primitive", [16, 23], 1, {}], ["depthStencil", [16, 25], 2], ["multisample", [16, 26], 1, {}], ["fragment", [16, 30], 2]]],
    ["GPUCommandEncoderDescriptor", [["label", [7], 1, ""]]],
    ["GPUPassTimestampWrites", [["querySet", [10, 65536, 0], 0], ["beginningOfPassWriteIndex", [0], 2], ["endOfPassWriteIndex", [0], 2]]],
    ["GPUComputePassDescriptor", [["label", [7], 1, ""], ["timestampWrites", [16, 33], 2]]],
    ["GPURenderPassColorAttachment", [["view", [10, 6, 0], 0], ["depthSlice", [0], 2], ["resolveTarget", [10, 6, 0], 2], ["clearValue", [17, 2, [16, 2]], 2], ["loadOp", [9, 21], 0], ["storeOp", [9, 22], 0]]],
    ["GPURenderPassDepthStencilAttachment", [["view", [10, 6, 0], 0], ["depthClearValue", [3], 2], ["depthLoadOp", [9, 21], 2], ["depthStoreOp", [9, 22], 2], ["depthReadOnly", [5], 1, false], ["stencilClearValue", [0], 1, 0], ["stencilLoadOp", [9, 21], 2], ["stencilStoreOp", [9, 22], 2], ["stencilReadOnly", [5], 1, false]]],
    ["GPURenderPassDescriptor", [["label", [7], 1, ""], ["colorAttachments", [14, [13, [16, 35]]], 0], ["depthStencilAttachment", [16, 36], 2], ["occlusionQuerySet", [10, 65536, 0], 2], ["timestampWrites", [16, 33], 2], ["maxDrawCount", [2], 1, 5e7]]],
    ["GPUCommandBufferDescriptor", [["label", [7], 1, ""]]],
    ["GPURenderBundleEncoderDescriptor", [["label", [7], 1, ""], ["colorFormats", [14, [13, [9, 0]]], 0], ["depthStencilFormat", [9, 0], 2], ["sampleCount", [0], 1, 1], ["depthReadOnly", [5], 1, false], ["stencilReadOnly", [5], 1, false]]],
    ["GPURenderBundleDescriptor", [["label", [7], 1, ""]]],
    ["GPUQuerySetDescriptor", [["label", [7], 1, ""], ["type", [9, 23], 0], ["count", [0], 0]]],
    ["GPUTexelCopyBufferLayout", [["offset", [2], 1, 0], ["bytesPerRow", [0], 2], ["rowsPerImage", [0], 2]]],
    ["GPUTexelCopyBufferInfo", [["offset", [2], 1, 0], ["bytesPerRow", [0], 2], ["rowsPerImage", [0], 2], ["buffer", [10, 1, 0], 0]]],
    ["GPUTexelCopyTextureInfo", [["texture", [10, 2, 0], 0], ["mipLevel", [0], 1, 0], ["origin", [17, 1, [16, 1]], 1, {}], ["aspect", [9, 3], 1, "all"]]],
    ["GPUCopyExternalImageDestInfo", [["texture", [10, 2, 0], 0], ["mipLevel", [0], 1, 0], ["origin", [17, 1, [16, 1]], 1, {}], ["aspect", [9, 3], 1, "all"], ["premultipliedAlpha", [5], 1, false]]]
  ];
  var OPS = [
    ["createBuffer", [["buffer", [12, 0]], ["descriptor", [16, 4]]]],
    ["createTexture", [["texture", [12, 1]], ["descriptor", [16, 5]]]],
    ["createView", [["view", [12, 2]], ["texture", [10, 2, 0]], ["descriptor", [16, 6]]]],
    ["createSampler", [["sampler", [12, 3]], ["descriptor", [16, 7]]]],
    ["createBindGroupLayout", [["layout", [12, 4]], ["descriptor", [16, 13]]]],
    ["createPipelineLayout", [["layout", [12, 5]], ["descriptor", [16, 14]]]],
    ["createBindGroup", [["group", [12, 6]], ["descriptor", [16, 16]]]],
    ["createShaderModule", [["module", [12, 7]], ["descriptor", [16, 17]]]],
    ["createComputePipeline", [["pipeline", [12, 9]], ["request", [0]], ["descriptor", [16, 19]]]],
    ["createRenderPipeline", [["pipeline", [12, 8]], ["request", [0]], ["descriptor", [16, 31]]]],
    ["getBindGroupLayout", [["layout", [12, 4]], ["pipeline", [10, 768, 0]], ["index", [0]]]],
    ["createCommandEncoder", [["encoder", [12, 10]], ["descriptor", [16, 32]]]],
    ["createRenderBundleEncoder", [["encoder", [12, 14]], ["descriptor", [16, 39]]]],
    ["createQuerySet", [["set", [12, 16]], ["descriptor", [16, 41]]]],
    ["destroy", [["object", [10, 65539, 0]]]],
    ["drop", [["object", [11]]]],
    ["mapAsync", [["buffer", [10, 1, 0]], ["request", [0]], ["mode", [0]], ["offset", [2]], ["size", [13, [2]]]]],
    ["writeMapped", [["buffer", [10, 1, 0]], ["offset", [2]], ["data", [8]]]],
    ["unmap", [["buffer", [10, 1, 0]]]],
    ["beginRenderPass", [["pass", [12, 11]], ["encoder", [10, 1024, 0]], ["descriptor", [16, 37]]]],
    ["beginComputePass", [["pass", [12, 12]], ["encoder", [10, 1024, 0]], ["descriptor", [16, 34]]]],
    ["copyBufferToBuffer", [["encoder", [10, 1024, 0]], ["source", [10, 1, 0]], ["sourceOffset", [2]], ["destination", [10, 1, 0]], ["destinationOffset", [2]], ["size", [13, [2]]]]],
    ["copyBufferToTexture", [["encoder", [10, 1024, 0]], ["source", [16, 43]], ["destination", [16, 44]], ["size", [17, 0, [16, 0]]]]],
    ["copyTextureToBuffer", [["encoder", [10, 1024, 0]], ["source", [16, 44]], ["destination", [16, 43]], ["size", [17, 0, [16, 0]]]]],
    ["copyTextureToTexture", [["encoder", [10, 1024, 0]], ["source", [16, 44]], ["destination", [16, 44]], ["size", [17, 0, [16, 0]]]]],
    ["clearBuffer", [["encoder", [10, 1024, 0]], ["buffer", [10, 1, 0]], ["offset", [2]], ["size", [13, [2]]]]],
    ["resolveQuerySet", [["encoder", [10, 1024, 0]], ["set", [10, 65536, 0]], ["first", [0]], ["count", [0]], ["destination", [10, 1, 0]], ["destinationOffset", [2]]]],
    ["finish", [["buffer", [12, 13]], ["encoder", [10, 1024, 0]], ["descriptor", [16, 38]]]],
    ["pushDebugGroup", [["encoder", [10, 23552, 0]], ["label", [7]]]],
    ["popDebugGroup", [["encoder", [10, 23552, 0]]]],
    ["insertDebugMarker", [["encoder", [10, 23552, 0]], ["label", [7]]]],
    ["setPipeline", [["pass", [10, 18432, 0]], ["pipeline", [10, 256, 0]]]],
    ["setBindGroup", [["pass", [10, 22528, 0]], ["index", [0]], ["group", [10, 64, 1]], ["offsets", [14, [0]]]]],
    ["setVertexBuffer", [["pass", [10, 18432, 0]], ["slot", [0]], ["buffer", [10, 1, 1]], ["offset", [2]], ["size", [13, [2]]]]],
    ["setIndexBuffer", [["pass", [10, 18432, 0]], ["buffer", [10, 1, 0]], ["format", [9, 15]], ["offset", [2]], ["size", [13, [2]]]]],
    ["draw", [["pass", [10, 18432, 0]], ["vertexCount", [0]], ["instanceCount", [0]], ["firstVertex", [0]], ["firstInstance", [0]]]],
    ["drawIndexed", [["pass", [10, 18432, 0]], ["indexCount", [0]], ["instanceCount", [0]], ["firstIndex", [0]], ["baseVertex", [1]], ["firstInstance", [0]]]],
    ["drawIndirect", [["pass", [10, 18432, 0]], ["buffer", [10, 1, 0]], ["offset", [2]]]],
    ["drawIndexedIndirect", [["pass", [10, 18432, 0]], ["buffer", [10, 1, 0]], ["offset", [2]]]],
    ["setViewport", [["pass", [10, 2048, 0]], ["x", [3]], ["y", [3]], ["width", [3]], ["height", [3]], ["minDepth", [3]], ["maxDepth", [3]]]],
    ["setScissorRect", [["pass", [10, 2048, 0]], ["x", [0]], ["y", [0]], ["width", [0]], ["height", [0]]]],
    ["setBlendConstant", [["pass", [10, 2048, 0]], ["color", [17, 2, [16, 2]]]]],
    ["setStencilReference", [["pass", [10, 2048, 0]], ["reference", [0]]]],
    ["beginOcclusionQuery", [["pass", [10, 2048, 0]], ["index", [0]]]],
    ["endOcclusionQuery", [["pass", [10, 2048, 0]]]],
    ["executeBundles", [["pass", [10, 2048, 0]], ["bundles", [14, [10, 32768, 0]]]]],
    ["setComputePipeline", [["pass", [10, 4096, 0]], ["pipeline", [10, 512, 0]]]],
    ["dispatchWorkgroups", [["pass", [10, 4096, 0]], ["x", [0]], ["y", [0]], ["z", [0]]]],
    ["dispatchWorkgroupsIndirect", [["pass", [10, 4096, 0]], ["buffer", [10, 1, 0]], ["offset", [2]]]],
    ["end", [["pass", [10, 6144, 0]]]],
    ["finishBundle", [["bundle", [12, 15]], ["encoder", [10, 16384, 0]], ["descriptor", [16, 40]]]],
    ["submit", [["buffers", [14, [10, 8192, 0]]]]],
    ["writeBuffer", [["buffer", [10, 1, 0]], ["offset", [2]], ["data", [8]]]],
    ["writeTexture", [["destination", [16, 44]], ["data", [8]], ["layout", [16, 42]], ["size", [17, 0, [16, 0]]]]],
    ["copyExternalImageToTexture", [["bitmap", [0]], ["sourceX", [0]], ["sourceY", [0]], ["flipY", [5]], ["destination", [16, 45]], ["size", [17, 0, [16, 0]]]]],
    ["onSubmittedWorkDone", [["request", [0]]]],
    ["pushErrorScope", [["filter", [9, 24]]]],
    ["popErrorScope", [["request", [0]]]],
    ["getCompilationInfo", [["module", [10, 128, 0]], ["request", [0]]]]
  ];
  var OP = Object.freeze({ createBuffer: 1, createTexture: 2, createView: 3, createSampler: 4, createBindGroupLayout: 5, createPipelineLayout: 6, createBindGroup: 7, createShaderModule: 8, createComputePipeline: 9, createRenderPipeline: 10, getBindGroupLayout: 11, createCommandEncoder: 12, createRenderBundleEncoder: 13, createQuerySet: 14, destroy: 15, drop: 16, mapAsync: 17, writeMapped: 18, unmap: 19, beginRenderPass: 20, beginComputePass: 21, copyBufferToBuffer: 22, copyBufferToTexture: 23, copyTextureToBuffer: 24, copyTextureToTexture: 25, clearBuffer: 26, resolveQuerySet: 27, finish: 28, pushDebugGroup: 29, popDebugGroup: 30, insertDebugMarker: 31, setPipeline: 32, setBindGroup: 33, setVertexBuffer: 34, setIndexBuffer: 35, draw: 36, drawIndexed: 37, drawIndirect: 38, drawIndexedIndirect: 39, setViewport: 40, setScissorRect: 41, setBlendConstant: 42, setStencilReference: 43, beginOcclusionQuery: 44, endOcclusionQuery: 45, executeBundles: 46, setComputePipeline: 47, dispatchWorkgroups: 48, dispatchWorkgroupsIndirect: 49, end: 50, finishBundle: 51, submit: 52, writeBuffer: 53, writeTexture: 54, copyExternalImageToTexture: 55, onSubmittedWorkDone: 56, pushErrorScope: 57, popErrorScope: 58, getCompilationInfo: 59 });
  var TY0 = [16, 4];
  var TY1 = [16, 5];
  var TY2 = [16, 6];
  var TY3 = [16, 7];
  var TY4 = [16, 13];
  var TY5 = [16, 14];
  var TY6 = [16, 16];
  var TY7 = [16, 17];
  var TY8 = [16, 19];
  var TY9 = [16, 31];
  var TY10 = [16, 32];
  var TY11 = [16, 39];
  var TY12 = [16, 41];
  var TY13 = [16, 37];
  var TY14 = [16, 34];
  var TY15 = [16, 43];
  var TY16 = [16, 44];
  var TY17 = [17, 0, [16, 0]];
  var TY18 = [16, 38];
  var TY19 = [17, 2, [16, 2]];
  var TY20 = [14, [10, 32768, 0]];
  var TY21 = [16, 40];
  var TY22 = [14, [10, 8192, 0]];
  var TY23 = [16, 42];
  var TY24 = [16, 45];
  function createBuffer(s, buffer, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = buffer;
      s.length = n;
      s.value(TY0, descriptor, "createBuffer: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 1);
  }
  function createTexture(s, texture, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = texture;
      s.length = n;
      s.value(TY1, descriptor, "createTexture: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 2);
  }
  function createView(s, view, texture, descriptor, ctx) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = view;
      a[n++] = texture;
      s.length = n;
      s.value(TY2, descriptor, "createView: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 3);
  }
  function createSampler(s, sampler, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = sampler;
      s.length = n;
      s.value(TY3, descriptor, "createSampler: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 4);
  }
  function createBindGroupLayout(s, layout, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = layout;
      s.length = n;
      s.value(TY4, descriptor, "createBindGroupLayout: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 5);
  }
  function createPipelineLayout(s, layout, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = layout;
      s.length = n;
      s.value(TY5, descriptor, "createPipelineLayout: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 6);
  }
  function createBindGroup(s, group, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = group;
      s.length = n;
      s.value(TY6, descriptor, "createBindGroup: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 7);
  }
  function createShaderModule(s, module, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = module;
      s.length = n;
      s.value(TY7, descriptor, "createShaderModule: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 8);
  }
  function createComputePipeline(s, pipeline, request, descriptor, ctx) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = pipeline;
      a[n++] = typeof request === "number" && request >>> 0 === request ? request : u32(request, "createComputePipeline: request");
      s.length = n;
      s.value(TY8, descriptor, "createComputePipeline: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 9);
  }
  function createRenderPipeline(s, pipeline, request, descriptor, ctx) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = pipeline;
      a[n++] = typeof request === "number" && request >>> 0 === request ? request : u32(request, "createRenderPipeline: request");
      s.length = n;
      s.value(TY9, descriptor, "createRenderPipeline: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 10);
  }
  function getBindGroupLayout(s, layout, pipeline, index) {
    const MOST = 4, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = layout;
    a[n++] = pipeline;
    a[n++] = typeof index === "number" && index >>> 0 === index ? index : u32(index, "getBindGroupLayout: index");
    a[start] = 11 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function createCommandEncoder(s, encoder, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = encoder;
      s.length = n;
      s.value(TY10, descriptor, "createCommandEncoder: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 12);
  }
  function createRenderBundleEncoder(s, encoder, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = encoder;
      s.length = n;
      s.value(TY11, descriptor, "createRenderBundleEncoder: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 13);
  }
  function createQuerySet(s, set, descriptor, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = set;
      s.length = n;
      s.value(TY12, descriptor, "createQuerySet: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 14);
  }
  function destroy(s, object) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = object;
    a[start] = 15 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function drop(s, object) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = object;
    a[start] = 16 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function mapAsync(s, buffer, request, mode, offset, size) {
    const MOST = 9, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = buffer;
    a[n++] = typeof request === "number" && request >>> 0 === request ? request : u32(request, "mapAsync: request");
    a[n++] = typeof mode === "number" && mode >>> 0 === mode ? mode : u32(mode, "mapAsync: mode");
    {
      const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "mapAsync: offset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    if (size === void 0) a[n++] = 0;
    else {
      a[n++] = 1;
      {
        const v = typeof size === "number" && size >>> 0 === size ? size : u64(size, "mapAsync: size");
        a[n++] = v >>> 0;
        a[n++] = v / 4294967296 >>> 0;
      }
    }
    a[start] = 17 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function writeMapped(s, buffer, offset, data) {
    const MOST = 6, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = buffer;
      {
        const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "writeMapped: offset");
        a[n++] = v >>> 0;
        a[n++] = v / 4294967296 >>> 0;
      }
      s.length = n;
      s.bytes(data, "writeMapped: data");
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 18);
  }
  function unmap(s, buffer) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = buffer;
    a[start] = 19 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function beginRenderPass(s, pass, encoder, descriptor, ctx) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = pass;
      a[n++] = encoder;
      s.length = n;
      s.value(TY13, descriptor, "beginRenderPass: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 20);
  }
  function beginComputePass(s, pass, encoder, descriptor, ctx) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = pass;
      a[n++] = encoder;
      s.length = n;
      s.value(TY14, descriptor, "beginComputePass: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 21);
  }
  function copyBufferToBuffer(s, encoder, source, sourceOffset, destination, destinationOffset, size) {
    const MOST = 11, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = encoder;
    a[n++] = source;
    {
      const v = typeof sourceOffset === "number" && sourceOffset >>> 0 === sourceOffset ? sourceOffset : u64(sourceOffset, "copyBufferToBuffer: sourceOffset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    a[n++] = destination;
    {
      const v = typeof destinationOffset === "number" && destinationOffset >>> 0 === destinationOffset ? destinationOffset : u64(destinationOffset, "copyBufferToBuffer: destinationOffset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    if (size === void 0) a[n++] = 0;
    else {
      a[n++] = 1;
      {
        const v = typeof size === "number" && size >>> 0 === size ? size : u64(size, "copyBufferToBuffer: size");
        a[n++] = v >>> 0;
        a[n++] = v / 4294967296 >>> 0;
      }
    }
    a[start] = 22 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function copyBufferToTexture(s, encoder, source, destination, size, ctx) {
    const MOST = 5, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = encoder;
      s.length = n;
      s.value(TY15, source, "copyBufferToTexture: source", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY16, destination, "copyBufferToTexture: destination", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY17, size, "copyBufferToTexture: size", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 23);
  }
  function copyTextureToBuffer(s, encoder, source, destination, size, ctx) {
    const MOST = 5, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = encoder;
      s.length = n;
      s.value(TY16, source, "copyTextureToBuffer: source", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY15, destination, "copyTextureToBuffer: destination", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY17, size, "copyTextureToBuffer: size", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 24);
  }
  function copyTextureToTexture(s, encoder, source, destination, size, ctx) {
    const MOST = 5, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = encoder;
      s.length = n;
      s.value(TY16, source, "copyTextureToTexture: source", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY16, destination, "copyTextureToTexture: destination", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY17, size, "copyTextureToTexture: size", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 25);
  }
  function clearBuffer(s, encoder, buffer, offset, size) {
    const MOST = 8, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = encoder;
    a[n++] = buffer;
    {
      const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "clearBuffer: offset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    if (size === void 0) a[n++] = 0;
    else {
      a[n++] = 1;
      {
        const v = typeof size === "number" && size >>> 0 === size ? size : u64(size, "clearBuffer: size");
        a[n++] = v >>> 0;
        a[n++] = v / 4294967296 >>> 0;
      }
    }
    a[start] = 26 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function resolveQuerySet(s, encoder, set, first, count, destination, destinationOffset) {
    const MOST = 8, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = encoder;
    a[n++] = set;
    a[n++] = typeof first === "number" && first >>> 0 === first ? first : u32(first, "resolveQuerySet: first");
    a[n++] = typeof count === "number" && count >>> 0 === count ? count : u32(count, "resolveQuerySet: count");
    a[n++] = destination;
    {
      const v = typeof destinationOffset === "number" && destinationOffset >>> 0 === destinationOffset ? destinationOffset : u64(destinationOffset, "resolveQuerySet: destinationOffset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    a[start] = 27 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function finish(s, buffer, encoder, descriptor, ctx) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = buffer;
      a[n++] = encoder;
      s.length = n;
      s.value(TY18, descriptor, "finish: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 28);
  }
  function pushDebugGroup(s, encoder, label) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = encoder;
      s.length = n;
      s.str(string(label, "pushDebugGroup: label"));
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 29);
  }
  function popDebugGroup(s, encoder) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = encoder;
    a[start] = 30 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function insertDebugMarker(s, encoder, label) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = encoder;
      s.length = n;
      s.str(string(label, "insertDebugMarker: label"));
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 31);
  }
  function setPipeline(s, pass, pipeline) {
    const MOST = 3, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = pipeline;
    a[start] = 32 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function setBindGroup(s, pass, index, group, offsets) {
    const MOST = 5, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    let a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof index === "number" && index >>> 0 === index ? index : u32(index, "setBindGroup: index");
    a[n++] = group;
    {
      const list = offsets, count = list.length >>> 0;
      if (n + count + MOST > s.capacity) {
        const at = s.length;
        s.length = n;
        s.reserve(count + MOST);
        s.length = at;
        a = s.words;
      }
      a[n++] = count;
      for (let i = 0; i < count; i++) a[n++] = u32(list[i], "setBindGroup: offsets");
    }
    a[start] = 33 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function setVertexBuffer(s, pass, slot, buffer, offset, size) {
    const MOST = 9, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof slot === "number" && slot >>> 0 === slot ? slot : u32(slot, "setVertexBuffer: slot");
    a[n++] = buffer;
    {
      const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "setVertexBuffer: offset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    if (size === void 0) a[n++] = 0;
    else {
      a[n++] = 1;
      {
        const v = typeof size === "number" && size >>> 0 === size ? size : u64(size, "setVertexBuffer: size");
        a[n++] = v >>> 0;
        a[n++] = v / 4294967296 >>> 0;
      }
    }
    a[start] = 34 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function setIndexBuffer(s, pass, buffer, format, offset, size) {
    const MOST = 9, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = buffer;
    a[n++] = enumIndex(ENUM_INDEX[15], format, "setIndexBuffer: format");
    {
      const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "setIndexBuffer: offset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    if (size === void 0) a[n++] = 0;
    else {
      a[n++] = 1;
      {
        const v = typeof size === "number" && size >>> 0 === size ? size : u64(size, "setIndexBuffer: size");
        a[n++] = v >>> 0;
        a[n++] = v / 4294967296 >>> 0;
      }
    }
    a[start] = 35 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function draw(s, pass, vertexCount, instanceCount, firstVertex, firstInstance) {
    const MOST = 6, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof vertexCount === "number" && vertexCount >>> 0 === vertexCount ? vertexCount : u32(vertexCount, "draw: vertexCount");
    a[n++] = typeof instanceCount === "number" && instanceCount >>> 0 === instanceCount ? instanceCount : u32(instanceCount, "draw: instanceCount");
    a[n++] = typeof firstVertex === "number" && firstVertex >>> 0 === firstVertex ? firstVertex : u32(firstVertex, "draw: firstVertex");
    a[n++] = typeof firstInstance === "number" && firstInstance >>> 0 === firstInstance ? firstInstance : u32(firstInstance, "draw: firstInstance");
    a[start] = 36 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function drawIndexed(s, pass, indexCount, instanceCount, firstIndex, baseVertex, firstInstance) {
    const MOST = 7, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof indexCount === "number" && indexCount >>> 0 === indexCount ? indexCount : u32(indexCount, "drawIndexed: indexCount");
    a[n++] = typeof instanceCount === "number" && instanceCount >>> 0 === instanceCount ? instanceCount : u32(instanceCount, "drawIndexed: instanceCount");
    a[n++] = typeof firstIndex === "number" && firstIndex >>> 0 === firstIndex ? firstIndex : u32(firstIndex, "drawIndexed: firstIndex");
    a[n++] = typeof baseVertex === "number" && (baseVertex | 0) === baseVertex ? baseVertex : i32(baseVertex, "drawIndexed: baseVertex");
    a[n++] = typeof firstInstance === "number" && firstInstance >>> 0 === firstInstance ? firstInstance : u32(firstInstance, "drawIndexed: firstInstance");
    a[start] = 37 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function drawIndirect(s, pass, buffer, offset) {
    const MOST = 5, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = buffer;
    {
      const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "drawIndirect: offset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    a[start] = 38 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function drawIndexedIndirect(s, pass, buffer, offset) {
    const MOST = 5, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = buffer;
    {
      const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "drawIndexedIndirect: offset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    a[start] = 39 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function setViewport(s, pass, x, y, width, height, minDepth, maxDepth) {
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
    a[start] = 40 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function setScissorRect(s, pass, x, y, width, height) {
    const MOST = 6, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof x === "number" && x >>> 0 === x ? x : u32(x, "setScissorRect: x");
    a[n++] = typeof y === "number" && y >>> 0 === y ? y : u32(y, "setScissorRect: y");
    a[n++] = typeof width === "number" && width >>> 0 === width ? width : u32(width, "setScissorRect: width");
    a[n++] = typeof height === "number" && height >>> 0 === height ? height : u32(height, "setScissorRect: height");
    a[start] = 41 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function setBlendConstant(s, pass, color, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = pass;
      s.length = n;
      s.value(TY19, color, "setBlendConstant: color", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 42);
  }
  function setStencilReference(s, pass, reference) {
    const MOST = 3, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof reference === "number" && reference >>> 0 === reference ? reference : u32(reference, "setStencilReference: reference");
    a[start] = 43 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function beginOcclusionQuery(s, pass, index) {
    const MOST = 3, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof index === "number" && index >>> 0 === index ? index : u32(index, "beginOcclusionQuery: index");
    a[start] = 44 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function endOcclusionQuery(s, pass) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[start] = 45 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function executeBundles(s, pass, bundles, ctx) {
    const MOST = 3, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = pass;
      s.length = n;
      s.value(TY20, bundles, "executeBundles: bundles", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 46);
  }
  function setComputePipeline(s, pass, pipeline) {
    const MOST = 3, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = pipeline;
    a[start] = 47 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function dispatchWorkgroups(s, pass, x, y, z) {
    const MOST = 5, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = typeof x === "number" && x >>> 0 === x ? x : u32(x, "dispatchWorkgroups: x");
    a[n++] = typeof y === "number" && y >>> 0 === y ? y : u32(y, "dispatchWorkgroups: y");
    a[n++] = typeof z === "number" && z >>> 0 === z ? z : u32(z, "dispatchWorkgroups: z");
    a[start] = 48 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function dispatchWorkgroupsIndirect(s, pass, buffer, offset) {
    const MOST = 5, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[n++] = buffer;
    {
      const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "dispatchWorkgroupsIndirect: offset");
      a[n++] = v >>> 0;
      a[n++] = v / 4294967296 >>> 0;
    }
    a[start] = 49 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function end(s, pass) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = pass;
    a[start] = 50 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function finishBundle(s, bundle, encoder, descriptor, ctx) {
    const MOST = 4, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = bundle;
      a[n++] = encoder;
      s.length = n;
      s.value(TY21, descriptor, "finishBundle: descriptor", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 51);
  }
  function submit(s, buffers, ctx) {
    const MOST = 2, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      s.length = n;
      s.value(TY22, buffers, "submit: buffers", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 52);
  }
  function writeBuffer(s, buffer, offset, data) {
    const MOST = 6, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = buffer;
      {
        const v = typeof offset === "number" && offset >>> 0 === offset ? offset : u64(offset, "writeBuffer: offset");
        a[n++] = v >>> 0;
        a[n++] = v / 4294967296 >>> 0;
      }
      s.length = n;
      s.bytes(data, "writeBuffer: data");
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 53);
  }
  function writeTexture(s, destination, data, layout, size, ctx) {
    const MOST = 6, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      s.length = n;
      s.value(TY16, destination, "writeTexture: destination", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.bytes(data, "writeTexture: data");
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY23, layout, "writeTexture: layout", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY17, size, "writeTexture: size", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 54);
  }
  function copyExternalImageToTexture(s, bitmap, sourceX, sourceY, flipY, destination, size, ctx) {
    const MOST = 7, start = s.begin(MOST);
    let a = s.words, n = start + 1;
    try {
      a[n++] = typeof bitmap === "number" && bitmap >>> 0 === bitmap ? bitmap : u32(bitmap, "copyExternalImageToTexture: bitmap");
      a[n++] = typeof sourceX === "number" && sourceX >>> 0 === sourceX ? sourceX : u32(sourceX, "copyExternalImageToTexture: sourceX");
      a[n++] = typeof sourceY === "number" && sourceY >>> 0 === sourceY ? sourceY : u32(sourceY, "copyExternalImageToTexture: sourceY");
      a[n++] = flipY ? 1 : 0;
      s.length = n;
      s.value(TY24, destination, "copyExternalImageToTexture: destination", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
      s.length = n;
      s.value(TY17, size, "copyExternalImageToTexture: size", ctx);
      n = s.length;
      s.reserve(MOST);
      a = s.words;
    } catch (error) {
      s.rollback(start);
      throw error;
    }
    s.end(start, n, 55);
  }
  function onSubmittedWorkDone(s, request) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = typeof request === "number" && request >>> 0 === request ? request : u32(request, "onSubmittedWorkDone: request");
    a[start] = 56 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function pushErrorScope(s, filter) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = enumIndex(ENUM_INDEX[24], filter, "pushErrorScope: filter");
    a[start] = 57 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function popErrorScope(s, request) {
    const MOST = 2, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = typeof request === "number" && request >>> 0 === request ? request : u32(request, "popErrorScope: request");
    a[start] = 58 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }
  function getCompilationInfo(s, module, request) {
    const MOST = 3, start = s.length;
    if (start + MOST > s.capacity) s.reserve(MOST);
    const a = s.words;
    let n = start + 1;
    a[n++] = module;
    a[n++] = typeof request === "number" && request >>> 0 === request ? request : u32(request, "getCompilationInfo: request");
    a[start] = 59 | n - start << 10;
    s.length = n;
    if (start === 0) s.onFirst?.();
  }

  // src/runtime/webgpu/encode.js
  var WORDS = 4096;
  var ARENA = 16384;
  var ELEMENT_TYPES = [
    "Uint8Array",
    "Int8Array",
    "Uint8ClampedArray",
    "Uint16Array",
    "Int16Array",
    "Uint32Array",
    "Int32Array",
    "Float32Array",
    "Float64Array",
    "BigInt64Array",
    "BigUint64Array",
    "Float16Array"
  ].filter((name) => typeof globalThis[name] === "function");
  var byteViews = /* @__PURE__ */ new WeakMap();
  var isArray = Array.isArray;
  var isView = ArrayBuffer.isView;
  var Stream = class {
    /**
     * `alloc(which, bytes)` answers memory native shares (0 words, 1 arena), or nothing: then the
     * stream keeps its own and passes it at each flush.
     */
    constructor(onFirst, alloc) {
      this.onFirst = onFirst;
      this.alloc = alloc;
      this.shared = false;
      this.length = 0;
      this.arenaLength = 0;
      this.arenaMark = 0;
      this.path = [];
      this.rangeStart = 0;
      this.rangeCount = -1;
      const words = alloc?.(0, WORDS * 4), arena = words && alloc?.(1, ARENA);
      this.shared = !!(words && arena);
      this._words(this.shared ? new Uint32Array(words) : new Uint32Array(WORDS));
      this._arena(this.shared ? new Uint8Array(arena) : new Uint8Array(ARENA));
    }
    // Memory of `bytes` for `which`: shared with native when the stream is, else its own.
    _memory(which, bytes) {
      if (this.shared) {
        const memory = this.alloc(which, bytes);
        if (memory) return memory;
        this._unshare();
      }
      return new ArrayBuffer(bytes);
    }
    _unshare() {
      this.shared = false;
      const words = new Uint32Array(this.capacity);
      words.set(this.words.subarray(0, this.length));
      this._words(words);
      const arena = new Uint8Array(this.arena.length);
      arena.set(this.arena.subarray(0, this.arenaLength));
      this._arena(arena);
    }
    _words(words) {
      this.words = words;
      this.capacity = words.length;
      this.f32 = new Float32Array(words.buffer);
      this.wordBytes = new Uint8Array(words.buffer);
    }
    _arena(arena) {
      this.arena = arena;
      this.views = {};
      for (const name of ELEMENT_TYPES) this.views[name] = new globalThis[name](arena.buffer, 0, arena.byteLength / globalThis[name].BYTES_PER_ELEMENT >>> 0);
      this.lastType = DataView;
      this.lastView = null;
      this.lastSize = 1;
    }
    /** Room for `k` more words past `length`. */
    reserve(k) {
      const need = this.length + k;
      if (need <= this.capacity) return;
      let size = this.capacity * 2;
      while (size < need) size *= 2;
      const words = new Uint32Array(this._memory(0, size * 4));
      words.set(this.words.subarray(0, this.length));
      this._words(words);
    }
    begin(most) {
      this.reserve(most);
      this.arenaMark = this.arenaLength;
      this.path.length = 0;
      return this.length;
    }
    end(start, n, code) {
      this.words[start] = code | n - start << OP_BITS;
      this.length = n;
      if (start === 0) this.onFirst?.();
    }
    rollback(start) {
      this.length = start;
      this.arenaLength = this.arenaMark;
      this.rangeStart = 0;
      this.rangeCount = -1;
    }
    /** Empties the stream after its words crossed. */
    clear() {
      this.length = 0;
      this.arenaLength = 0;
    }
    _arenaReserve(bytes) {
      const offset = this.arenaLength + 7 & ~7;
      const need = offset + bytes;
      if (need > this.arena.length) {
        let size = this.arena.length * 2;
        while (size < need) size *= 2;
        const arena = new Uint8Array(this._memory(1, size));
        arena.set(this.arena.subarray(0, this.arenaLength));
        this._arena(arena);
      }
      this.arenaLength = need;
      return offset;
    }
    _span(offset, length) {
      let n = this.length;
      if (n + 2 > this.capacity) this.reserve(2);
      const a = this.words;
      a[n++] = offset;
      a[n++] = length;
      this.length = n;
    }
    /** A string as UTF-8 in the arena: two words, offset and byte length. */
    str(text) {
      const count = text.length;
      if (count === 0) {
        this._span(0, 0);
        return;
      }
      const offset = this._arenaReserve(count * 3);
      const arena = this.arena;
      let at = offset;
      for (let i = 0; i < count; i++) {
        let c = text.charCodeAt(i);
        if (c < 128) {
          arena[at++] = c;
          continue;
        }
        if (c < 2048) {
          arena[at++] = 192 | c >> 6;
          arena[at++] = 128 | c & 63;
          continue;
        }
        if (c >= 55296 && c < 57344) {
          const next = i + 1 < count ? text.charCodeAt(i + 1) : 0;
          if (c < 56320 && next >= 56320 && next < 57344) {
            c = 65536 + (c - 55296 << 10) + (next - 56320);
            i++;
            arena[at++] = 240 | c >> 18;
            arena[at++] = 128 | c >> 12 & 63;
            arena[at++] = 128 | c >> 6 & 63;
            arena[at++] = 128 | c & 63;
            continue;
          }
          c = 65533;
        }
        arena[at++] = 224 | c >> 12;
        arena[at++] = 128 | c >> 6 & 63;
        arena[at++] = 128 | c & 63;
      }
      this.arenaLength = at;
      this._span(offset, at - offset);
    }
    /** The element range of the next `bytes()`, in the source's own elements. */
    range(start, count) {
      this.rangeStart = start;
      this.rangeCount = count;
    }
    /** Copies a buffer source (or the range set by `range()`) into the arena: two words. */
    bytes(data, what) {
      const start = this.rangeStart, count = this.rangeCount;
      this.rangeStart = 0;
      this.rangeCount = -1;
      let source, from, length;
      if (isView(data)) {
        const type = data.constructor;
        let view = this.lastView, size = this.lastSize;
        if (type !== this.lastType) {
          view = data instanceof DataView ? null : this.views[type?.name] ?? this.views.Uint8Array;
          size = view === null ? 1 : data.BYTES_PER_ELEMENT;
          this.lastType = type;
          this.lastView = view;
          this.lastSize = size;
        }
        const total = view === null ? void 0 : data.length;
        if (total === void 0) {
          source = this._byteView(data.buffer);
          from = data.byteOffset + start;
          length = count < 0 ? data.byteLength - start : count;
        } else {
          const elements = count < 0 ? total - start : count;
          const offset2 = this._arenaReserve(elements * size);
          if (this.lastType !== type) {
            view = this.views[type?.name] ?? this.views.Uint8Array;
            this.lastType = type;
            this.lastView = view;
            this.lastSize = size;
          }
          if (view === this.views.Uint8Array && size !== 1) {
            this.arena.set(new Uint8Array(data.buffer, data.byteOffset + start * size, elements * size), offset2);
          } else if (start === 0 && elements === total) {
            view.set(data, offset2 / size);
          } else if (elements <= 64) {
            for (let i = 0, at = offset2 / size; i < elements; i++) view[at + i] = data[start + i];
          } else {
            view.set(data.subarray(start, start + elements), offset2 / size);
          }
          this._span(offset2, elements * size);
          return;
        }
      } else if (data instanceof ArrayBuffer || typeof SharedArrayBuffer === "function" && data instanceof SharedArrayBuffer) {
        source = this._byteView(data);
        from = start;
        length = count < 0 ? data.byteLength - start : count;
      } else {
        throw typeError(`${what}: expected an ArrayBuffer or a view of one`);
      }
      const offset = this._arenaReserve(length);
      if (length <= 64) for (let i = 0; i < length; i++) this.arena[offset + i] = source[from + i];
      else this.arena.set(source.subarray(from, from + length), offset);
      this._span(offset, length);
    }
    _byteView(buffer) {
      let view = byteViews.get(buffer);
      if (!view || view.byteLength !== buffer.byteLength) byteViews.set(buffer, view = new Uint8Array(buffer));
      return view;
    }
    _word(value) {
      this.reserve(1);
      this.words[this.length++] = value;
    }
    /** Where the value being converted sits, for an error message. */
    where(what) {
      return this.path.length ? `${what}.${this.path.join(".")}` : what;
    }
    /**
     * Converts `v` to the table type `type` and writes it: the walker for dictionaries, unions and
     * lists. `ctx.resolve(object, mask, nullable)` answers an object's id.
     */
    value(type, v, what, ctx) {
      switch (type[0]) {
        case T.u32:
          this._word(u32(v, this.where(what)));
          return;
        case T.u16c:
          this._word(clampU16(v));
          return;
        case T.i32:
          this._word(i32(v, this.where(what)));
          return;
        case T.bool:
          this._word(v ? 1 : 0);
          return;
        case T.f32:
          this.reserve(1);
          this.f32[this.length++] = float(v, this.where(what));
          return;
        case T.u64: {
          const x = u64(v, this.where(what));
          this.reserve(2);
          this.words[this.length++] = x >>> 0;
          this.words[this.length++] = x / 4294967296 >>> 0;
          return;
        }
        case T.f64:
          F64[0] = double(v, this.where(what));
          this.reserve(2);
          this.words[this.length++] = F64W[0];
          this.words[this.length++] = F64W[1];
          return;
        case T.enum:
          this._word(enumIndex(ENUM_INDEX[type[1]], v, this.where(what)));
          return;
        case T.str:
          this.str(string(v, this.where(what)));
          return;
        case T.id:
          this._word(ctx.resolve(v, type[1], type[2] === 1, this.where(what)));
          return;
        case T.opt:
          if (v === void 0) {
            this._word(0);
            return;
          }
          this._word(1);
          this.value(type[1], v, what, ctx);
          return;
        case T.list: {
          const items = isArray(v) ? v : this._sequence(v, what);
          const count = items.length;
          this._word(count);
          for (let i = 0; i < count; i++) {
            this.path.push(i);
            this.value(type[1], items[i], what, ctx);
            this.path.pop();
          }
          return;
        }
        case T.record: {
          if (v === null || typeof v !== "object") {
            if (v === void 0) {
              this._word(0);
              return;
            }
            throw typeError(`${this.where(what)}: a record must be an object`);
          }
          const keys = Object.keys(v);
          this._word(keys.length);
          for (const key of keys) {
            this.str(key);
            this.path.push(key);
            this.value(type[1], v[key], what, ctx);
            this.path.pop();
          }
          return;
        }
        case T.dict: {
          if (v === null || v === void 0) v = EMPTY2;
          else if (typeof v !== "object" && typeof v !== "function") throw typeError(`${this.where(what)}: a dictionary must be an object`);
          const members = DICTS[type[1]][1];
          for (let i = 0; i < members.length; i++) {
            const member = members[i];
            const name = member[0], mode = member[2];
            let x = v[name];
            this.path.push(name);
            if (x === void 0) {
              if (mode === 0) throw typeError(`${this.where(what)} is required`);
              if (mode === 2) {
                this._word(0);
                this.path.pop();
                continue;
              }
              x = member[3];
            } else if (mode === 2) this._word(1);
            this.value(member[1], x, what, ctx);
            this.path.pop();
          }
          return;
        }
        case T.union:
          this._union(UNIONS[type[1]], type[2], v, what, ctx);
          return;
      }
      throw typeError(`${this.where(what)}: type ${type[0]} cannot be written here`);
    }
    _sequence(v, what) {
      if (v === null || typeof v !== "object" && typeof v !== "function" || typeof v[Symbol.iterator] !== "function")
        throw typeError(`${this.where(what)}: a sequence must be iterable`);
      return Array.from(v);
    }
    // Unions arrive in either IDL form and cross in one.
    _union(name, wire, v, what, ctx) {
      const sequence = v !== null && typeof v === "object" && (isArray(v) || typeof v[Symbol.iterator] === "function");
      switch (name) {
        case "Extent3D": {
          if (!sequence) {
            this.value(wire, v, what, ctx);
            return;
          }
          const items = isArray(v) ? v : Array.from(v);
          if (items.length < 1 || items.length > 3) throw typeError(`${this.where(what)}: a GPUExtent3D sequence holds 1 to 3 values, not ${items.length}`);
          this._word(u32(items[0], this.where(what)));
          this._word(items.length > 1 ? u32(items[1], this.where(what)) : 1);
          this._word(items.length > 2 ? u32(items[2], this.where(what)) : 1);
          return;
        }
        case "Origin3D": {
          if (!sequence) {
            this.value(wire, v, what, ctx);
            return;
          }
          const items = isArray(v) ? v : Array.from(v);
          if (items.length > 3) throw typeError(`${this.where(what)}: a GPUOrigin3D sequence holds at most 3 values, not ${items.length}`);
          for (let i = 0; i < 3; i++) this._word(i < items.length ? u32(items[i], this.where(what)) : 0);
          return;
        }
        case "Color": {
          if (!sequence) {
            this.value(wire, v, what, ctx);
            return;
          }
          const items = isArray(v) ? v : Array.from(v);
          if (items.length !== 4) throw typeError(`${this.where(what)}: a GPUColor sequence holds 4 values, not ${items.length}`);
          for (let i = 0; i < 4; i++) this.value(F64_TYPE, items[i], what, ctx);
          return;
        }
        case "BindingResource": {
          if (ctx.isObject(v)) {
            this._word(ctx.resolve(v, BINDABLE, false, this.where(what)));
            this._word(0);
            this._word(0);
            this._word(0);
            return;
          }
          if (v === null || typeof v !== "object") throw typeError(`${this.where(what)}: a binding resource is a GPUSampler, GPUTextureView, GPUTexture, GPUBuffer or GPUBufferBinding`);
          if (v.buffer === void 0) throw typeError(`${this.where(what)}.buffer is required`);
          this.path.push("buffer");
          this._word(ctx.resolve(v.buffer, BUFFER, false, this.where(what)));
          this.path.pop();
          this.value(U64_TYPE, v.offset === void 0 ? 0 : v.offset, what, ctx);
          this.value(OPT_U64_TYPE, v.size, what, ctx);
          return;
        }
        case "Layout": {
          if (v === "auto") {
            this._word(0);
            return;
          }
          if (typeof v === "string") throw typeError(`${this.where(what)}: '${v}' is neither a GPUPipelineLayout nor 'auto'`);
          this.value(wire, v, what, ctx);
          return;
        }
      }
      throw typeError(`${this.where(what)}: unknown union ${name}`);
    }
  };
  var EMPTY2 = Object.freeze({});
  var F64_TYPE = [T.f64];
  var U64_TYPE = [T.u64];
  var OPT_U64_TYPE = [T.opt, [T.u64]];
  var BINDABLE = 1 << KIND.sampler | 1 << KIND.textureView | 1 << KIND.texture | 1 << KIND.buffer;
  var BUFFER = 1 << KIND.buffer;

  // tests/support/webgpu-cases.mjs
  var { T: T2, OPS: OPS2, DICTS: DICTS2, ENUMS: ENUMS2, UNIONS: UNIONS2 } = stream_exports;
  var STRINGS = ["\u03BB-WGSL \u2713 \u{1F409}", ""];
  function cases() {
    const out = [];
    for (const [name, args] of OPS2) {
      for (const full of [true, false]) {
        let next = 1;
        const ids = {};
        const fresh = (kind) => {
          const id = next++;
          if (kind !== void 0) ids[id] = kind;
          return id;
        };
        const sample = (type, top) => {
          switch (type[0]) {
            case T2.u32:
              return full ? [4294967295, 4294967295] : [0, 0];
            case T2.i32:
              return full ? [-2147483648, -2147483648] : [7, 7];
            case T2.u64:
              return full ? [2 ** 53 - 1, 2 ** 53 - 1] : [0, 0];
            case T2.f32:
              return full ? [1.5, 1.5] : [0.25, 0.25];
            case T2.f64:
              return full ? [-2.25, -2.25] : [0.5, 0.5];
            case T2.bool:
              return [full, full];
            case T2.u16c:
              return full ? [7e4, 65535] : [2.5, 2];
            case T2.str:
              return full ? [STRINGS[0], STRINGS[0]] : [STRINGS[1], STRINGS[1]];
            case T2.bytes:
              return full ? [new Uint8Array([1, 2, 3, 4, 250]), [1, 2, 3, 4, 250]] : [new Uint8Array(0), []];
            case T2.enum: {
              const values = ENUMS2[type[1]];
              const value = full ? values[values.length - 1] : values[0];
              return [value, value];
            }
            case T2.id: {
              if (!full && type[2] === 1) return top ? [0, 0] : [null, 0];
              const kind = Math.log2(type[1] & -type[1]);
              const id = fresh(kind);
              return top ? [id, id] : [{ $id: id }, id];
            }
            case T2.anyId: {
              const id = fresh(0);
              return [id, id];
            }
            case T2.new: {
              const id = fresh();
              return [id, id];
            }
            case T2.opt: {
              if (!full) return [void 0, null];
              return sample(type[1], top);
            }
            case T2.list: {
              if (!full) return [[], []];
              const a = sample(type[1], false), b = sample(type[1], false);
              return [[a[0], b[0]], [a[1], b[1]]];
            }
            case T2.record:
              return full ? [{ a: 1.5, \u03BB: -2.25 }, [["a", 1.5], ["\u03BB", -2.25]]] : [{}, []];
            case T2.dict:
              return dictionary(type[1]);
            case T2.union:
              return union(UNIONS2[type[1]], type[2]);
          }
          throw Error(`no sample for type ${type[0]}`);
        };
        const dictionary = (index) => {
          const input = {}, expect2 = {};
          for (const [member, type, mode, value] of DICTS2[index][1]) {
            if (full || mode === 0) {
              const [given2, decoded] = sample(type, false);
              input[member] = given2;
              expect2[member] = decoded;
            } else if (mode === 1) {
              expect2[member] = defaulted(type, value);
            } else {
              expect2[member] = null;
            }
          }
          return [input, expect2];
        };
        const defaulted = (type, value) => {
          switch (type[0]) {
            case T2.dict: {
              const out2 = {};
              for (const [member, inner, mode, value2] of DICTS2[type[1]][1]) out2[member] = mode === 1 ? defaulted(inner, value2) : null;
              return out2;
            }
            case T2.union:
              return UNIONS2[type[1]] === "Origin3D" ? { x: 0, y: 0, z: 0 } : value;
            case T2.record:
              return Object.entries(value);
            default:
              return value;
          }
        };
        const union = (name2) => {
          switch (name2) {
            case "Extent3D":
              return full ? [{ width: 4, height: 5, depthOrArrayLayers: 6 }, { width: 4, height: 5, depthOrArrayLayers: 6 }] : [[4], { width: 4, height: 1, depthOrArrayLayers: 1 }];
            case "Origin3D":
              return full ? [[1, 2, 3], { x: 1, y: 2, z: 3 }] : [{}, { x: 0, y: 0, z: 0 }];
            case "Color":
              return full ? [[0.5, 0.25, -1.5, 1.5], { r: 0.5, g: 0.25, b: -1.5, a: 1.5 }] : [{ r: 0.5, g: 0.5, b: 0.5, a: 0.25 }, { r: 0.5, g: 0.5, b: 0.5, a: 0.25 }];
            case "BindingResource": {
              if (!full) {
                const id2 = fresh(3);
                return [{ $id: id2 }, { resource: id2, offset: 0, size: null }];
              }
              const id = fresh(0);
              return [{ buffer: { $id: id }, offset: 256, size: 64 }, { resource: id, offset: 256, size: 64 }];
            }
            case "Layout": {
              if (!full) return ["auto", 0];
              const id = fresh(5);
              return [{ $id: id }, id];
            }
          }
          throw Error(`no sample for union ${name2}`);
        };
        const given = [], expect = { op: name };
        for (const [arg, type] of args) {
          const [input, decoded] = sample(type, true);
          given.push(input);
          expect[arg] = decoded;
        }
        out.push({ op: name, variant: full ? "full" : "minimal", args: given, expect, ids });
      }
    }
    return out;
  }
  var placeholders = {
    resolve: (value, mask, nullable, what) => {
      if (value === null || value === void 0) {
        if (nullable) return 0;
        throw TypeError(`${what}: required`);
      }
      if (typeof value !== "object" || !("$id" in value)) throw TypeError(`${what}: not an object`);
      return value.$id;
    },
    isObject: (value) => value !== null && typeof value === "object" && "$id" in value
  };
  function encode(item) {
    const s = new Stream();
    stream_exports[item.op](s, ...item.args, placeholders);
    return { words: Array.from(s.words.subarray(0, s.length)), arena: Array.from(s.arena.subarray(0, s.arenaLength)) };
  }
  function publish() {
    globalThis.__webgpuCases = () => JSON.stringify(cases().map((item) => ({ ...item, args: void 0, ...encode(item) })));
  }

  // <stdin>
  publish();
})();
