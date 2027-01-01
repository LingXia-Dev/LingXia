# Canvas

A `<canvas>` lets you draw with code, with the same 2D context as on the web. Use it for thousands of
marks, ink from a finger or motion that your code computes. This page has a chart, a pad to sign on and a
spinner:

```tsx
import {
  useCanvas,
  useEnv,
  useLocal,
  useRef,
  type CanvasContext,
  type CanvasFrame,
  type CanvasSize,
  type PointerInputEvent,
} from '@lingxia/view';

const weeks = [12, 19, 8, 15, 22, 17, 25];

// A draw function takes the context and the size.
// The same function draws in a WebView page.
function drawBars(
  ctx: CanvasContext,
  { width, height }: CanvasSize,
  values: readonly number[],
) {
  const top = Math.max(...values),
    step = width / values.length;
  ctx.fillStyle = 'chart-1';
  values.forEach((value, i) => {
    const bar = ((height - 24) * value) / top;
    ctx.fillRect(i * step + 4, height - 20 - bar, step - 8, bar);
  });
  ctx.fillStyle = 'text-muted';
  ctx.font = '0.75em sans-serif';
  ctx.textAlign = 'center';
  values.forEach((value, i) =>
    ctx.fillText(String(value), i * step + step / 2, height - 4),
  );
}

function Pad() {
  const pad = useCanvas();
  const last = useRef<[number, number] | null>(null);
  const onPointer = (event: PointerInputEvent) => {
    const at: [number, number] = [event.x, event.y];
    const from = last.current;
    if (event.phase === 'move' && from) {
      pad.append(ctx => {
        ctx.strokeStyle = 'accent';
        ctx.lineWidth = 3;
        ctx.lineCap = 'round';
        ctx.beginPath();
        ctx.moveTo(...from);
        ctx.lineTo(...at);
        ctx.stroke();
      });
    }
    last.current = event.phase === 'up' || event.phase === 'cancel' ? null : at;
  };
  return (
    <canvas
      ref={pad}
      onPointer={onPointer}
      aria-label="Signature"
      className="h-40 rounded-xl border border-line bg-surface"
    />
  );
}

function Spinner() {
  const env = useEnv();
  const tick = (ctx: CanvasContext, { width, height, timeMs }: CanvasFrame) => {
    ctx.translate(width / 2, height / 2);
    ctx.rotate(timeMs / 600);
    ctx.strokeStyle = 'accent';
    ctx.lineWidth = 4;
    ctx.lineCap = 'round';
    ctx.beginPath();
    ctx.arc(0, 0, 16, 0, 1.5 * Math.PI);
    ctx.stroke();
  };
  const still = (ctx: CanvasContext, size: CanvasSize) =>
    tick(ctx, { ...size, timeMs: 0, deltaMs: 0 });
  return (
    <canvas
      paint={still}
      paintFrame={env.reducedMotion ? undefined : tick}
      frameRate={30}
      aria-label="Loading"
      className="size-12"
    />
  );
}

export function render() {
  const values = useLocal(weeks);
  return (
    <page className="p-4 gap-4">
      <canvas
        paint={(ctx, size) => drawBars(ctx, size, values.value)}
        aria-label="Sales by week"
        className="h-48"
      />
      <Pad />
      <Spinner />
    </page>
  );
}
```

For a normal chart, `@liulidesign/charts` is less work. For an icon or a fixed shape, use a `<vector>`.

## Draw a picture

Give the canvas `paint`, a function that gets the context `ctx` and the size. Distances are px from the
top-left corner. You do not have to think about the density of the screen.

It runs when the component renders, when the canvas changes size, and when someone changes the system's
text size. Each time, it starts with a fresh context.

Put a heavy canvas in a component of its own. Then it is not drawn again each time something else on the
page changes.

You can use the theme's colors by name: `ctx.fillStyle = 'chart-1'`. When the phone goes dark, the colors
change and your code need not run again.

## Draw from a handler

To add to a picture without rendering the page, attach a `useCanvas()` handle as `ref`:

- `append(paint)` draws on top of what is there. The pad above does this for each move.
- `draw(paint)` starts a new picture.

Both work in a handler or when data arrives in a stream, not in render.

If the canvas also has a `paint`, its next render draws that and drops what you appended. So when a
stroke ends, keep it in a `useLocal` that `paint` draws too.

For smooth ink, go through `event.samples ?? [event]` on a `move`. When the page is slower than the finger,
`samples` has every position since the last event, and a pen's `pressure`.

## Motion: `paintFrame`

`paintFrame` draws the whole picture anew for each frame. It gets the size and two times, in
milliseconds:

- `timeMs`: how long this canvas has been running;
- `deltaMs`: how long since its last frame. Move things by this, so that they are equally fast on every
  device.

It runs only while the page and the canvas are on screen. Pass `undefined` to pause it:
`paintFrame={playing ? tick : undefined}`.

When someone has turned motion off, a decoration should stand still and a game should go on. That is
yours to decide: read `env.reducedMotion`, as the spinner does.

Do not `set` a `useLocal` in each frame, because that renders the page. Do it for events, such as a new
score. Keep what changes in each frame, such as positions and particles, in a `useRef`: changing it
renders nothing.

## Fingers and pens

`onPointer` works on a canvas as elsewhere: see [Follow a finger](interaction.md#follow-a-finger).

**To draw with a pen**, put `onPointer` and `onPinch` on the canvas. Draw while `pointerType` is `pen`,
and let two fingers move and zoom the paper. A palm on the screen is ignored while the pen is down.

**To hold a tool button with a finger while the pen draws**, wrap the canvas and the button in one
element with `multiPointer` and `onPointer`, and leave `onPointer` off both.

**For several fingers**, as in a game, add `multiPointer` to the canvas. Keep the positions in a `useRef`, and read them in `paintFrame`:

```tsx
import { useRef, type CanvasContext, type CanvasFrame } from '@lingxia/view';

type Finger = { x: number; y: number };

function draw(
  ctx: CanvasContext,
  frame: CanvasFrame,
  fingers: Map<number, Finger>,
) {
  ctx.clearRect(0, 0, frame.width, frame.height);
  ctx.fillStyle = 'chart-1';
  for (const { x, y } of fingers.values()) ctx.fillRect(x - 20, y - 20, 40, 40);
}

export function render() {
  const fingers = useRef(new Map<number, Finger>());
  return (
    <page>
      <canvas
        multiPointer
        aria-label="Game"
        className="h-80"
        onPointer={({ phase, pointerId, x, y }) => {
          if (phase === 'down' || phase === 'move')
            fingers.current.set(pointerId, { x, y });
          else if (phase === 'up' || phase === 'cancel')
            fingers.current.delete(pointerId);
        }}
        paintFrame={(ctx, frame) => draw(ctx, frame, fingers.current)}
      />
    </page>
  );
}
```

Keep controls away from the edges of the screen, where the system's own gestures win. To zoom, use
`onPinch`; it cannot go together with `multiPointer`.

## Pan a canvas

Drag with the middle button to move the picture. Or focus the field, hold Space and drag.
Choose the tool on `down` so the drag can finish even if the field loses focus.

```tsx
import { useLocal, useRef } from '@lingxia/view';

export function render() {
  const name = useLocal(''), hand = useLocal(false);
  const pan = useLocal({ x: 0, y: 0 });
  const start = useRef<{ x: number, y: number } | null>(null);
  return (
    <page className="p-4 gap-2">
      <input aria-label="Name" bind={name}
        heldKeys={{ Space: ({ held }) => hand.set(held) }} />
      <canvas aria-label="Picture" className="h-48 bg-surface-sunken" middleButton
        onPointer={({ phase, button, x, y }) => {
          if (phase === 'down' && (button === 'middle' || hand.value))
            start.current = { x: x - pan.value.x, y: y - pan.value.y };
          if (phase === 'move' && start.current)
            pan.set({ x: x - start.current.x, y: y - start.current.y });
          if (phase === 'up' || phase === 'cancel') start.current = null;
        }}
        paint={ctx => {
          ctx.translate(pan.value.x, pan.value.y);
          ctx.fillStyle = 'accent';
          ctx.fillRect(48, 48, 64, 64);
        }} />
      <button onClick={() => pan.set({ x: 0, y: 0 })}>Reset</button>
    </page>
  );
}
```

## Write text on it

`font` takes the CSS shorthand: `'italic 600 15px Inter, sans-serif'`. Write the size of labels in `em`,
as `'0.75em sans-serif'`. They then grow with the reader's text size.

## Save the picture

`await pad.toImage({ scale, type, quality })` writes a PNG or JPEG to a temporary file and gives you its
path, for an `<image src>` or an upload.

## WebGPU

For 3D or a game engine, `context="webgpu"` gives the canvas to your engine. `onContext` gets the canvas
and its size, and returns a function that stops the engine:

```jsx
import * as THREE from 'three/webgpu';

export function render() {
  return (
    <page title="three.js">
      <canvas context="webgpu" className="grow" aria-label="A turning knot"
        onContext={async ({ canvas, width, height, scale, signal }) => {
          const renderer = new THREE.WebGPURenderer({ canvas, antialias: true });
          renderer.setDrawingBufferSize(width, height, scale);

          const scene = new THREE.Scene();
          const camera = new THREE.PerspectiveCamera(45, width / height);
          camera.position.z = 8;
          const knot = new THREE.Mesh(
            new THREE.TorusKnotGeometry(),
            new THREE.MeshNormalMaterial(),
          );
          scene.add(knot);
          await renderer.init();

          let frame = 0;
          const draw = () => {
            if (signal.aborted) return;
            knot.rotation.y = performance.now() / 1000;
            renderer.render(scene, camera);
            frame = requestAnimationFrame(draw);
          };
          draw();
          return () => { cancelAnimationFrame(frame); renderer.dispose(); };
        }}
      />
    </page>
  );
}
```

- **three.js**: import `three/webgpu`, and set the size with `setDrawingBufferSize`, since the canvas has
  no `style`. For a large scene, `await renderer.compileAsync(scene, camera)` before the first frame.
- **PixiJS**: import `pixi.js/unsafe-eval`, and create a `WebGPURenderer` with a small `DOMAdapter`.
  There is a complete one in `components/pond/view.ts` of `examples/lingxia-game`.

WebGPU needs Metal, Vulkan or Direct3D 12, and an app built with its graphics part. Without them, `navigator.gpu?.requestAdapter()` gives null. Show
a message and a way back.

## Details

### `paint`

- It never runs before the canvas has a size. The size is the content box, inside padding and border.
- A drawing that is the same as the last one changes nothing.
- It also runs again when a web font has loaded.

### The handle

- `useCanvas()` also has `focus()`, `reveal()` and `box`, as a `useElement()` handle does. A 2D canvas
  takes no other handle. A WebGPU canvas takes `useElement()`.
- `draw` and `append` throw in render. On a canvas that has left the page, they do nothing.
- You can append without end. After many, or one that would pass a limit, what is shown becomes pixels at
  the screen's density, and new drawing goes on top. Those pixels keep their colors in dark mode and
  their size when the canvas changes. If a picture must follow the theme, use `draw`.
- `toImage` waits for the images in the drawing. It rejects with `code: 'VIEW_CANVAS'` if one fails or
  the picture is not ready within 10 seconds. `scale` is device pixels per px, and is the screen's unless
  you set it. A JPEG has black where nothing is drawn, as on the web.

### `paintFrame`

- `timeMs` is 0 on the first frame and moves only with frames that were drawn. It stops with the canvas
  and goes on where it stopped. `deltaMs` is 0 on the first frame and at most 100.
- In each frame, your handlers get their input first, then every moving canvas draws, in the order of the
  page, and then the frame is shown.
- Frames do not queue. If yours is slow, one is left out, and `deltaMs` tells you.
- `frameRate` limits how often it runs, for a live chart that does not need 120 frames a second.
- While no frames run, `paint` shows. Without a `paint`, the last frame stays.
- For a still background, put two canvases on top of each other, so that a frame draws only what moves.

### What the context has

It works as the web standard says, with the same defaults and errors. What it lacks is not in its types
either.

| Group | Members |
| --- | --- |
| State | `save`, `restore`, `reset`, `globalAlpha`, `globalCompositeOperation` |
| Transforms | `translate`, `rotate`, `scale`, `transform`, `setTransform`, `getTransform`, `resetTransform` |
| Paths | `beginPath`, `closePath`, `moveTo`, `lineTo`, `bezierCurveTo`, `quadraticCurveTo`, `arc`, `arcTo`, `ellipse`, `rect`, `roundRect`, `Path2D` |
| Drawing | `fill`, `stroke`, `clip`, `fillRect`, `strokeRect`, `clearRect`, `isPointInPath`, `isPointInStroke` |
| Lines | `lineWidth`, `lineCap`, `lineJoin`, `miterLimit`, `setLineDash`, `getLineDash`, `lineDashOffset` |
| Paint | `fillStyle`, `strokeStyle`, `createLinearGradient`, `createRadialGradient`, `createConicGradient`, `createPattern` |
| Effects | `shadowColor`, `shadowBlur`, `shadowOffsetX`, `shadowOffsetY`, `filter` |
| Text | `fillText`, `strokeText`, `measureText`, `font`, `textAlign`, `textBaseline`, `direction`, `letterSpacing`, `wordSpacing`, `fontKerning`, `fontStretch`, `fontVariantCaps`, `textRendering` |
| Images | `drawImage`, `imageSmoothingEnabled`, `imageSmoothingQuality` |
| Pixels | `ImageData`, `createImageData`, `putImageData` |

Beyond the web's context, there are:

- the size as the second argument of `paint`;
- theme colors, also with a strength: `'accent'`, `'chart-1/40'`;
- image paths and URLs in `drawImage(src, …)` and `createPattern(src, repetition)`, as in `<image src>`.
  They are drawn once loaded. An `ImageBitmap` or a 2D `OffscreenCanvas` is drawn at once, as it is at
  that moment;
- `points(xy, radius)`, `rects(xywh)` and `lines(xy)`, which draw many marks or a long line in one call;
- `toImage` on the handle, instead of `toDataURL`;
- `currentColor`, the text color of the canvas, as the first fill and stroke. A drawing that sets no
  color can therefore be read in dark mode.

Two members are missing on purpose. `ctx.canvas` would give a `width` in px, where the web's is in device
pixels. `getImageData` cannot work, because the drawing is recorded and there are no pixels to read; use
`toImage`.

### Effects

- `filter` draws `blur()`, `opacity()` and `drop-shadow()` with absolute lengths. The color functions,
  such as `grayscale()` and `brightness()`, are ignored and reported.
- `putImageData` writes one pixel per px and ignores the transform, alpha, compositing and clips, as the
  standard says.
- Shadows and filters cost time, and more where shapes overlap. A few are fine. Hundreds of overlapping
  ones in `paintFrame` do not reach 60 frames a second on a phone. Draw such a shadow once, as a shape of
  its own.

### Colors and fonts

- `fillStyle`, `strokeStyle` and gradient stops take any CSS color (`'#f80'`, `'tomato'`,
  `'rgb(0 0 0 / 50%)'`, `'oklch(70% 0.1 200)'`), a theme color, `light-dark()` and `color-mix()`. A mix
  of theme colors follows dark mode too. Gradients blend in sRGB, as on the web.
- In `font`, `px` and `pt` are fixed. `em`, `rem`, `%` and words such as `large` follow the font size of
  the canvas, and so the system's text size. The default is `10px sans-serif`, as on the web.
- `measureText` measures with the font as it will be drawn. When a web font loads, text drawn through a
  handle is laid out again by itself.
- A color or font that the canvas cannot take is ignored, and the one before stays, as on the web. A
  development build reports it once, and a test fails on it.

### Errors and limits

- A wrong call throws where the standard does, with its error name and `code: 'VIEW_CANVAS'`: a bad
  gradient stop is a `SyntaxError`, a negative radius an `IndexSizeError`, a wrong number of arguments to
  `drawImage` a `TypeError`. A call with a number that is not finite is ignored.
- The `canvas*` limits in [Limits and compatibility](limits-and-compatibility.md) bound a drawing. Going
  past one does not throw. The canvas keeps its picture and reports the limit once, which fails a test.
  In a frame, drawings past `canvasWork` wait for the next one.
- When your own code throws, `paintFrame` stops until a render passes a new one.

### Rules for WebGPU

- It takes no `paint` or `paintFrame`.
- `onResize` gives the engine its new `width`, `height` and `scale`. `maxScale` limits the scale, for a
  scene too heavy to draw at every device pixel.
- When the graphics device is lost, `onContext` runs again with a new canvas. Build GPU objects there,
  and keep the state of the game outside.
- `onPointer` hears the input. Elements laid over the canvas are ordinary View elements.
- `requestAdapter()` also gives null where the CPU draws the page.

### Accessibility

`aria-label` is required. A screen reader and a test see the canvas as one image with that name. If
people can choose parts of a chart, lay real elements over those parts.

### In tests

With `view.environment({ still: true })`, `paintFrame` runs once at `timeMs` 0, and then only when the
test says so. `await view.advanceFrames(count, deltaMs)` runs `count` frames, `deltaMs` apart, and
resolves once the last is shown. A test can therefore check any frame exactly.

### The same drawing in a WebView page

`<Canvas>` from `@lingxia/webview/react` takes the same `paint`, `paintFrame` and `frameRate`, and a ref
with `draw` and `append`. So one draw function works in both:

```tsx
// shared/draw.ts: typed against the context, not a renderer.
import type { CanvasContext, CanvasSize } from '@lingxia/webview'; // or '@lingxia/view'
export function drawBars(
  ctx: CanvasContext, size: CanvasSize, values: readonly number[],
) { … }

// A WebView page.
import { Canvas } from '@lingxia/webview/react';
<Canvas aria-label="Sales by week" className="h-40"
  paint={(ctx, size) => drawBars(ctx, size, weeks)} />
```

- It takes care of the screen's density, draws again after a resize or a switch to dark, and pauses
  `paintFrame` off screen. `timeMs` and `deltaMs` are the same, with `deltaMs` at most 100.
- The context is the browser's, with the additions above. Theme colors and `app.*` read the page's
  `--lx-*` variables, and `currentColor` is the default. `points`, `rects` and `lines` draw one path
  each. `getImageData` and other members that the View lacks are not in the type.
- Input is written for each: `onPointer` here, the browser's pointer events there. The function that
  draws the stroke can be shared.
- Only the View has `toImage`.
- An HTML page without React uses `attachCanvas(element, { paint, paintFrame })` from `@lingxia/webview`.
