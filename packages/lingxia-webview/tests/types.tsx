// A draw function typed against the View is a WebView canvas's `paint`/`paintFrame`, and back.
import type { CanvasContext as ViewContext, CanvasFrame as ViewFrame, CanvasSize as ViewSize } from '@lingxia/view';
import { Canvas, type CanvasContext, type CanvasHandle } from '../dist/react/index.js';
import { attachCanvas } from '../dist/index.js';
import { drawWeek, spin } from './shared-draw.ts';

declare const host: HTMLElement;
declare const pad: { current: CanvasHandle | null };
const week = [1, 2, 3];
export const page = (
  <Canvas
    aria-label="Sales by week"
    className="h-40"
    paint={(ctx, size) => drawWeek(ctx, size, week)}
    paintFrame={spin}
    frameRate={30}
    ref={pad}
  />
);
attachCanvas(host, { paint: (ctx, size) => drawWeek(ctx, size, week) });
pad.current?.append((ctx) => ctx.points([1, 2], 3));

export const back = (ctx: CanvasContext, size: ViewSize) => {
  const view: ViewContext = ctx;
  drawWeek(view, size, week);
};
export const frame = (ctx: CanvasContext, at: ViewFrame) => spin(ctx, at);

// @ts-expect-error the size is the argument, never on the context
attachCanvas(host, { paint: (ctx) => ctx.canvas });
