// The synchronous errors of the binding: every throw and early rejection the spec defines at the
// call, from the spec's explicit throw steps and the CTS api,validation tests. Plan revision 2 §3
// cites each row; tests/webgpu-sync-errors.test.mjs has one test per row, named by its id.
export const SYNC_ERRORS = Object.freeze([
  // A. WebIDL conversions.
  ['A1', 'any dictionary', 'a required member missing', 'TypeError'],
  ['A2', 'any enum', 'a value not in the enum', 'TypeError'],
  ['A3', '[EnforceRange] integers', 'NaN, ±Infinity, or out of range after truncation', 'TypeError'],
  ['A4', 'restricted float/double', 'NaN or ±Infinity', 'TypeError'],
  ['A5', 'GPU* arguments and members', 'anything but an object of the right kind', 'TypeError'],
  // B. Explicit throw steps.
  ['B1', 'createBuffer', 'mappedAtCreation with a size not a multiple of 4', 'RangeError'],
  ['B2', 'createBuffer / mapAsync', 'the mapping cannot be allocated', 'RangeError'],
  ['B3', 'getMappedRange', 'unmapped, misaligned, outside the mapping or overlapping', 'OperationError'],
  ['B4', 'mapAsync', 'mapState is not "unmapped": an early rejection', 'OperationError'],
  ['B5', 'mapAsync', 'other validation: a deferred rejection', 'OperationError'],
  ['B6', 'mapAsync', 'device lost, or cancelled by unmap()', 'AbortError'],
  ['B7', 'queue.writeBuffer', 'range past the data, or bytes not a multiple of 4; elements of a TypedArray', 'OperationError'],
  ['B8', 'setBindGroup(Uint32Array)', 'start + length past the data', 'RangeError'],
  ['B9', 'GPUCanvasContext.configure', 'format not a canvas format, TRANSIENT_ATTACHMENT, or a format needing a feature', 'TypeError'],
  ['B10', 'getCurrentTexture', 'not configured', 'InvalidStateError'],
  ['B11', 'texture formats in descriptors', 'a format that needs a feature the device lacks', 'TypeError'],
  ['B12', 'createView', 'swizzle not four of rgba01', 'TypeError'],
  ['B13', 'createQuerySet', 'timestamp without timestamp-query', 'TypeError'],
  ['B14', 'createRenderPipeline', 'a src1 blend factor without dual-source-blending', 'TypeError'],
  ['B15', 'GPUColor / GPUOrigin / GPUExtent3D sequences', 'the wrong length', 'TypeError'],
  ['B16', 'a mapped range', 'detached by anything but unmap: not met (plain ArrayBuffer)', 'none'],
  // C. Rejections the binding decides.
  ['C1', 'requestDevice', 'a feature unknown or not on the adapter', 'TypeError'],
  ['C2', 'requestDevice', 'an unknown or better-than-adapter limit, a bad alignment, a consumed adapter', 'OperationError'],
  ['C3', 'requestAdapter', 'an unknown featureLevel resolves null; a bad enum rejects', 'null / TypeError'],
  ['C4', 'popErrorScope', 'an empty stack (null on a lost device)', 'OperationError'],
  ['C5', 'create*PipelineAsync', 'conversion → TypeError; validation → GPUPipelineError', 'TypeError / GPUPipelineError'],
  ['C6', 'requestDevice', 'a fifth live device, or no current page', 'OperationError / InvalidStateError'],
].map(([id, call, condition, result]) => Object.freeze({ id, call, condition, result })));
