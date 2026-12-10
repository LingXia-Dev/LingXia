// The event's canvas goes straight into the engines, with no cast, under either lib.
import { WebGPURenderer } from 'three/webgpu';
import { Application, autoDetectRenderer } from 'pixi.js';
import type { CanvasContextEvent, CanvasResizeEvent } from '../../src/index.js';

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

export function page(resize: (event: CanvasResizeEvent) => void) {
  return (
    <page>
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
