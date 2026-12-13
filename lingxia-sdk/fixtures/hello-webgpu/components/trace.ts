// A recorded WebGPU call mix: the calls one frame of a scene makes on its encoders, passes and
// queue, with objects as indices into `objects` and data as byte counts. `record` takes one from a
// running scene; `replay` plays it back on a bench device, so the binding's share of a scene's
// frame is measured without the scene's own JS.

/** An object a frame uses, by what replay makes in its place. */
export type TraceObject = { kind: 'buffer'; size: number } | { kind: 'bindGroup' } | { kind: 'renderPipeline' } | { kind: 'textureView' } | { kind: 'querySet' };
/** One call: method, then arguments; `{ $: n }` is object n, `{ bytes: n }` n bytes of data. */
export type TraceCall = [string, ...unknown[]];
export interface Trace { name: string; objects: TraceObject[]; frame: TraceCall[] }

const RECORDED: Record<string, string[]> = {
  GPUCommandEncoder: ['beginRenderPass', 'copyBufferToBuffer', 'copyTextureToTexture', 'finish'],
  GPURenderPassEncoder: ['setPipeline', 'setBindGroup', 'setVertexBuffer', 'setIndexBuffer', 'draw', 'drawIndexed', 'setViewport', 'setScissorRect', 'setStencilReference', 'setBlendConstant', 'executeBundles', 'end'],
  GPUQueue: ['writeBuffer', 'submit'],
};
const KINDS: Record<string, TraceObject['kind']> = {
  GPUBuffer: 'buffer', GPUBindGroup: 'bindGroup', GPURenderPipeline: 'renderPipeline', GPUTextureView: 'textureView', GPUQuerySet: 'querySet',
};

/**
 * Records the next frame's calls, from when this is called until `stop()`: the classes are the
 * `GPU*` globals, wrapped and restored. Encoders and passes the frame makes are not objects: each
 * call goes to the current one, as a frame makes them in order.
 */
export function record(name: string, scope: Record<string, any> = globalThis as any) {
  const objects: TraceObject[] = [], frame: TraceCall[] = [], ids = new Map<object, number>();
  const restore: (() => void)[] = [];
  const arg = (value: any): unknown => {
    if (value === null || value === undefined || typeof value !== 'object') return value;
    const kind = KINDS[value.constructor?.name];
    if (kind) {
      if (!ids.has(value)) { ids.set(value, objects.length); objects.push(kind === 'buffer' ? { kind, size: value.size } : { kind } as TraceObject); }
      return { $: ids.get(value) };
    }
    if (ArrayBuffer.isView(value) || value instanceof ArrayBuffer) return { bytes: value.byteLength };
    if (Array.isArray(value)) return value.map(arg);
    return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, arg(item)]));
  };
  for (const [className, methods] of Object.entries(RECORDED)) {
    const proto = scope[className]?.prototype;
    if (!proto) continue;
    for (const method of methods) {
      const original = proto[method];
      if (typeof original !== 'function') continue;
      proto[method] = function (this: unknown, ...args: unknown[]) {
        if (method === 'writeBuffer') {
          // What it sends, in bytes: element offsets and sizes of a typed array are elements.
          const [buffer, offset, data, dataOffset = 0, size] = args as [unknown, number, any, number, number | undefined];
          const element = ArrayBuffer.isView(data) ? (data as any).BYTES_PER_ELEMENT ?? 1 : 1;
          const total = ArrayBuffer.isView(data) ? data.byteLength / element : data.byteLength;
          frame.push([method, arg(buffer), offset, { bytes: ((size ?? total - dataOffset) * element) | 0 }]);
        } else frame.push([method, ...args.map(arg)]);
        return original.apply(this, args);
      };
      restore.push(() => { proto[method] = original; });
    }
  }
  return {
    stop(): Trace {
      for (const undo of restore) undo();
      return { name, objects, frame };
    },
  };
}

/** What `replay` needs of the dev hook: raw creates and the device's stream. */
export interface Raw { create(device: GPUDevice, op: string, ...args: unknown[]): any }

/** Makes `trace`'s objects on `device` (decode-only: they need not be valid) and answers its frame. */
export function replay(device: GPUDevice, raw: Raw, trace: Trace, view: GPUTextureView) {
  const layout = raw.create(device, 'createBindGroupLayout', { entries: [] });
  const module = raw.create(device, 'createShaderModule', { code: '' });
  const objects = trace.objects.map(object => {
    switch (object.kind) {
      case 'buffer': return raw.create(device, 'createBuffer', { size: object.size, usage: 0x2ff & ~3 });
      case 'bindGroup': return raw.create(device, 'createBindGroup', { layout, entries: [] });
      case 'renderPipeline': return raw.create(device, 'createRenderPipeline', 0, { layout: 'auto', vertex: { module }, fragment: { module, targets: [{ format: 'bgra8unorm' }] } });
      case 'querySet': return raw.create(device, 'createQuerySet', { type: 'occlusion', count: 1 });
      default: return view;
    }
  });
  const buffers = new Map<number, Uint8Array>();
  const value = (item: any): unknown => {
    if (item === null || typeof item !== 'object') return item;
    if ('$' in item) return objects[item.$];
    if ('bytes' in item) { if (!buffers.has(item.bytes)) buffers.set(item.bytes, new Uint8Array(item.bytes)); return buffers.get(item.bytes); }
    if (Array.isArray(item)) return item.map(value);
    return Object.fromEntries(Object.entries(item).map(([key, inner]) => [key, value(inner)]));
  };
  // Arguments resolved once: a frame replays with no allocation of its own.
  const calls = trace.frame.map(([method, ...args]) => [method, args.map(value)] as const);
  const list: unknown[] = [null];
  return {
    calls: calls.length,
    frame() {
      let encoder: any = null, pass: any = null;
      for (const [method, args] of calls) {
        switch (method) {
          case 'beginRenderPass': encoder ??= device.createCommandEncoder(); pass = encoder.beginRenderPass(args[0]); break;
          case 'end': pass.end(); pass = null; break;
          case 'finish': list[0] = (encoder ?? device.createCommandEncoder()).finish(); encoder = null; break;
          case 'submit': device.queue.submit(list as GPUCommandBuffer[]); break;
          case 'writeBuffer': (device.queue.writeBuffer as any)(...args); break;
          case 'copyBufferToBuffer': case 'copyTextureToTexture': encoder ??= device.createCommandEncoder(); encoder[method](...args); break;
          default: pass[method](...args);
        }
      }
    },
  };
}
