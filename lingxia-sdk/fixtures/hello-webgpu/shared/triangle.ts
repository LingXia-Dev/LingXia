// The raw WebGPU triangle: a vertex buffer, a uniform angle and one pipeline, drawn into the
// canvas each animation frame. Also what the host's GPU test runs, so it imports nothing.

export const SHADER = /* wgsl */ `
struct Out { @builtin(position) position: vec4f, @location(0) color: vec3f }
@group(0) @binding(0) var<uniform> angle: f32;
@vertex fn vs(@location(0) p: vec2f, @location(1) color: vec3f) -> Out {
  let s = sin(angle);
  let c = cos(angle);
  return Out(vec4f(p.x * c - p.y * s, p.x * s + p.y * c, 0.0, 1.0), color);
}
@fragment fn fs(input: Out) -> @location(0) vec4f { return vec4f(input.color, 1.0); }
`;

// x, y, r, g, b per corner.
const VERTICES = new Float32Array([
  0.0, 0.8, 1, 0, 0,
  -0.7, -0.6, 0, 1, 0,
  0.7, -0.6, 0, 0, 1,
]);

export interface Triangle {
  /** Draws one frame at `angle` radians into the canvas's current texture. */
  draw(angle: number): void;
}

/** Builds the triangle's GPU objects on `device` and configures `context` with them. */
export function triangle(device: GPUDevice, context: GPUCanvasContext, format: GPUTextureFormat): Triangle {
  context.configure({ device, format, alphaMode: 'opaque' });
  const vertices = device.createBuffer({ label: 'triangle vertices', size: VERTICES.byteLength, usage: GPUBufferUsage.VERTEX | GPUBufferUsage.COPY_DST });
  device.queue.writeBuffer(vertices, 0, VERTICES);
  const uniform = device.createBuffer({ label: 'triangle angle', size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
  const module = device.createShaderModule({ label: 'triangle', code: SHADER });
  const pipeline = device.createRenderPipeline({
    label: 'triangle',
    layout: 'auto',
    vertex: {
      module,
      buffers: [{ arrayStride: 20, attributes: [{ format: 'float32x2', offset: 0, shaderLocation: 0 }, { format: 'float32x3', offset: 8, shaderLocation: 1 }] }],
    },
    fragment: { module, targets: [{ format }] },
  });
  const group = device.createBindGroup({ layout: pipeline.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: uniform } }] });
  const angle = new Float32Array(4);
  const attachment: GPURenderPassColorAttachment = { view: undefined as unknown as GPUTextureView, loadOp: 'clear', storeOp: 'store', clearValue: { r: 0.08, g: 0.08, b: 0.1, a: 1 } };
  const pass: GPURenderPassDescriptor = { colorAttachments: [attachment] };
  return {
    draw(radians) {
      angle[0] = radians;
      device.queue.writeBuffer(uniform, 0, angle);
      attachment.view = context.getCurrentTexture().createView();
      const encoder = device.createCommandEncoder();
      const p = encoder.beginRenderPass(pass);
      p.setPipeline(pipeline);
      p.setBindGroup(0, group);
      p.setVertexBuffer(0, vertices);
      p.draw(3);
      p.end();
      device.queue.submit([encoder.finish()]);
    },
  };
}
