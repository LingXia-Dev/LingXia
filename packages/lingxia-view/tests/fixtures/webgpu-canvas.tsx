// The event's canvas goes straight into the engines, with no cast, under either lib.
import { WebGPURenderer } from 'three/webgpu';
import { Application, autoDetectRenderer } from 'pixi.js';
import { OffscreenCanvas, useCanvas, useElement, type CanvasContextEvent, type OffscreenCanvasRenderingContext2D, type CanvasProps, type CanvasResizeEvent } from '../../src/index.js';

export async function openThree(event: CanvasContextEvent) {
  const renderer = new WebGPURenderer({ canvas: event.canvas, antialias: true });
  await renderer.init();
  renderer.setDrawingBufferSize(event.width, event.height, event.scale);
  return () => renderer.dispose();
}

export async function openPixi(event: CanvasContextEvent) {
  const app = new Application();
  await app.init({ canvas: event.canvas, preference: 'webgpu', width: event.width, height: event.height, resolution: event.scale });
  const renderer = await autoDetectRenderer({ canvas: event.canvas, preference: 'webgpu' });
  return () => { app.destroy(); renderer.destroy(); };
}

export function contexts(event: CanvasContextEvent) {
  // The event's canvas always has its context.
  const context: GPUCanvasContext = event.canvas.getContext('webgpu');
  const none: null = event.canvas.getContext('webgl2');
  const flat: null = event.canvas.getContext('2d');
  const signal: AbortSignal = event.signal;
  return [context, none, flat, signal];
}

export function dynamicContexts(event: CanvasContextEvent, type: string) {
  // A type known only at run time may name the supported context.
  const maybe: GPUCanvasContext | null = event.canvas.getContext(type);
  // @ts-expect-error it may be null
  const sure: GPUCanvasContext = event.canvas.getContext(type);
  const offscreen = new OffscreenCanvas(4, 4);
  const flat: OffscreenCanvasRenderingContext2D | null = offscreen.getContext('2d');
  const gpu: GPUCanvasContext | null = offscreen.getContext('webgpu');
  const none: null = offscreen.getContext('webgl');
  const either: OffscreenCanvasRenderingContext2D | GPUCanvasContext | null = offscreen.getContext(type);
  // @ts-expect-error a run-time type may be 2D, not only WebGPU
  const onlyGpu: GPUCanvasContext | null = offscreen.getContext(type);
  return [maybe, sure, flat, gpu, none, either, onlyGpu];
}

export function page(resize: (event: CanvasResizeEvent) => void) {
  const game = useElement();
  const pad = useCanvas();
  // A WebGPU canvas's ref is an element handle: its box, never a 2D draw.
  const gpuProps: CanvasProps = { context: 'webgpu', 'aria-label': 'preview', ref: game, onContext() {} };
  game.box?.width;
  // @ts-expect-error an element handle has no 2D drawing
  game.draw(() => {});
  // @ts-expect-error a WebGPU canvas does not take a useCanvas handle
  const crossed: CanvasProps = { context: 'webgpu', 'aria-label': 'preview', ref: pad, onContext() {} };
  // @ts-expect-error a 2D canvas takes useCanvas, not useElement
  const flatCrossed: CanvasProps = { 'aria-label': 'chart', ref: game };
  return (
    <page>
      <canvas {...gpuProps}/>
      <canvas aria-label="Pad" ref={pad}/>
      {/* @ts-expect-error a WebGPU canvas does not take a useCanvas handle */}
      <canvas context="webgpu" aria-label="Crossed" ref={pad} onContext={openThree}/>
      {[crossed, flatCrossed].length}
      <canvas context="webgpu" aria-label="Game" onContext={openThree} onResize={resize} maxScale={2}/>
      <canvas context="webgpu" aria-label="Fish" onContext={async event => { await openPixi(event); }}/>
      {/* @ts-expect-error a WebGPU canvas is drawn by its engine, not by paint */}
      <canvas context="webgpu" aria-label="Both" onContext={openThree} paint={() => {}}/>
      {/* @ts-expect-error onContext belongs to a WebGPU canvas */}
      <canvas aria-label="Plain" onContext={openThree}/>
      {/* @ts-expect-error a WebGPU canvas needs onContext */}
      <canvas context="webgpu" aria-label="Empty"/>
      <canvas aria-label="Chart" paint={() => {}}/>
    </page>
  );
}
