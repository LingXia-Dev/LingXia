import type { CanvasContext, CanvasFrame, CanvasSize } from "../generated/canvas.js";
import { ColorResolver, subscribeAppearance } from "./colors.js";
import { wrapContext } from "./context.js";

/** Records a picture: the same function a View `<canvas paint>` takes. */
export type CanvasPaint = (ctx: CanvasContext, size: CanvasSize) => void;
/** Records one frame: the same function a View `<canvas paintFrame>` takes. */
export type CanvasFramePaint = (ctx: CanvasContext, frame: CanvasFrame) => void;

/** The View `<canvas>` props a WebView canvas takes. */
export interface CanvasOptions {
  /** Records the picture: on each update, a resize and an appearance change, once laid out. */
  paint?: CanvasPaint;
  /** Records a whole picture each display frame while the canvas is on screen; removing it keeps the last frame. */
  paintFrame?: CanvasFramePaint;
  /** Caps `paintFrame`'s rate; the display's own rate by default. */
  frameRate?: number;
}

/** A canvas handle for handlers, as the View's `useCanvas()`. */
export interface CanvasHandle {
  /** Records `paint` in place of the picture. A `paint` option redraws over it on the next update. */
  draw(paint: CanvasPaint): void;
  /** Records `paint` on top of the picture; a `paint` option or the next frame replaces it. */
  append(paint: CanvasPaint): void;
}

export interface CanvasController extends CanvasHandle {
  /** Takes new options, as a re-render does: `paint` runs again unless frames are running. */
  update(options: CanvasOptions): void;
  /** Stops the frame loop and removes the canvas. */
  destroy(): void;
}

interface ImageEntry {
  image: HTMLImageElement;
  waiting: Set<() => void>;
}
const images = new Map<string, ImageEntry>();

function loadedImage(src: string, onLoad: () => void): HTMLImageElement | undefined {
  let entry = images.get(src);
  if (!entry) {
    const image = new Image();
    const created: ImageEntry = { image, waiting: new Set() };
    image.onload = () => {
      for (const wake of [...created.waiting]) wake();
      created.waiting.clear();
    };
    image.src = src;
    images.set(src, (entry = created));
  }
  if (entry.image.complete && entry.image.naturalWidth > 0) return entry.image;
  entry.waiting.add(onLoad);
  return undefined;
}

/**
 * Draws a View-style canvas filling `host`: pixel-ratio scaling, resize, the frame loop (paused
 * off screen and while the page is hidden) and repaints on an appearance change.
 */
export function attachCanvas(host: HTMLElement, options: CanvasOptions = {}): CanvasController {
  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  Object.assign(canvas.style, { position: "absolute", left: "0", top: "0", width: "100%", height: "100%", display: "block" });
  if (getComputedStyle(host).position === "static") host.style.position = "relative";
  host.appendChild(canvas);
  const raw = canvas.getContext("2d")!;
  const colors = new ColorResolver(canvas);

  let opts = options;
  let size: CanvasSize = { width: 0, height: 0 };
  let scale = 1;
  let base: CanvasPaint | undefined;
  let appended: CanvasPaint[] = [];
  // The last frame, replayed when an appearance change or resize repaints a stopped animation.
  let lastFrame: { fn: CanvasFramePaint; time: number } | undefined;
  let failed: CanvasFramePaint | undefined;
  let onScreen = true;
  let raf = 0;
  let last: number | undefined;
  let time = 0;
  let destroyed = false;

  const scaleDefaults = () => raw.setTransform(scale, 0, 0, scale, 0, 0);
  const { ctx, begin } = wrapContext(raw, {
    color: colors.resolve,
    image: (src) => loadedImage(src, repaint),
    scale: () => scale,
    reset() {
      const own = raw as { reset?: () => void };
      if (typeof own.reset === "function") own.reset();
      else canvas.width = canvas.width;
      scaleDefaults();
    },
  });

  const sized = () => size.width > 0 && size.height > 0;
  const animating = () => !!opts.paintFrame && opts.paintFrame !== failed;
  const running = () => animating() && onScreen && document.visibilityState === "visible" && sized();

  function clear() {
    raw.save();
    raw.setTransform(1, 0, 0, 1, 0, 0);
    raw.clearRect(0, 0, canvas.width, canvas.height);
    raw.restore();
  }

  function record<A>(fn: (ctx: CanvasContext, arg: A) => void, arg: A): boolean {
    raw.save();
    begin();
    try {
      fn(ctx, arg);
      return true;
    } catch (error) {
      console.error("Canvas drawing failed:", error);
      return false;
    } finally {
      raw.restore();
    }
  }

  function repaint() {
    if (destroyed || !sized() || running()) return;
    const paint = opts.paint;
    clear();
    if (paint) {
      appended = [];
      lastFrame = undefined;
      record(paint, size);
      return;
    }
    if (base) record(base, size);
    else if (lastFrame) record(lastFrame.fn, { ...size, timeMs: lastFrame.time, deltaMs: 0 });
    for (const fn of appended) record(fn, size);
  }

  function frame(now: number) {
    raf = 0;
    const paintFrame = opts.paintFrame;
    if (!running() || !paintFrame) return;
    const rate = opts.frameRate;
    // A little early still counts, or a 60 Hz cap on a 60 Hz display would drop every other frame.
    if (rate && rate > 0 && last !== undefined && now - last < 1000 / rate - 2) {
      raf = requestAnimationFrame(frame);
      return;
    }
    const delta = last === undefined ? 0 : Math.min(now - last, 100);
    last = now;
    time += delta;
    clear();
    appended = [];
    base = undefined;
    lastFrame = { fn: paintFrame, time };
    if (!record(paintFrame, { width: size.width, height: size.height, timeMs: time, deltaMs: delta })) {
      failed = paintFrame;
      lastFrame = undefined;
      repaint();
      return;
    }
    raf = requestAnimationFrame(frame);
  }

  function schedule() {
    if (!raf && running()) raf = requestAnimationFrame(frame);
  }

  function layout() {
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    const ratio = window.devicePixelRatio || 1;
    if (width === size.width && height === size.height && ratio === scale) return;
    size = { width, height };
    scale = ratio;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    scaleDefaults();
    if (running()) schedule();
    else repaint();
  }

  const resize = new ResizeObserver(layout);
  resize.observe(host);
  let resolution: MediaQueryList | undefined;
  const watchResolution = () => {
    resolution?.removeEventListener?.("change", onResolution);
    resolution = window.matchMedia?.(`(resolution: ${window.devicePixelRatio || 1}dppx)`);
    resolution?.addEventListener?.("change", onResolution);
  };
  function onResolution() {
    watchResolution();
    layout();
  }
  watchResolution();
  const visibility = new IntersectionObserver((entries) => {
    onScreen = entries[entries.length - 1].isIntersecting;
    schedule();
  });
  visibility.observe(host);
  const onVisibility = () => schedule();
  document.addEventListener("visibilitychange", onVisibility);
  const unsubscribe = subscribeAppearance(() => {
    colors.clear();
    repaint();
  });
  layout();

  return {
    update(next) {
      opts = next;
      if (next.paintFrame !== failed) failed = undefined;
      if (running()) schedule();
      else if (next.paint) repaint();
    },
    draw(paint) {
      base = paint;
      appended = [];
      lastFrame = undefined;
      if (!sized() || running()) return;
      clear();
      record(paint, size);
    },
    append(paint) {
      appended.push(paint);
      if (sized() && !running()) record(paint, size);
    },
    destroy() {
      destroyed = true;
      if (raf) cancelAnimationFrame(raf);
      resize.disconnect();
      visibility.disconnect();
      resolution?.removeEventListener?.("change", onResolution);
      document.removeEventListener("visibilitychange", onVisibility);
      unsubscribe();
      canvas.remove();
    },
  };
}
