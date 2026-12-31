# Canvas

```tsx
import { useCanvas, useEnv, useLocal, useRef, type CanvasContext, type CanvasFrame, type CanvasSize, type PointerInputEvent } from '@lingxia/view';

const weeks = [12, 19, 8, 15, 22, 17, 25];

// A draw function takes the context and the size: the same function draws in a WebView page.
function drawBars(ctx: CanvasContext, { width, height }: CanvasSize, values: readonly number[]) {
  const top = Math.max(...values), step = width / values.length;
  ctx.fillStyle = 'chart-1';
  values.forEach((value, i) => {
    const bar = (height - 24) * value / top;
    ctx.fillRect(i * step + 4, height - 20 - bar, step - 8, bar);
  });
  ctx.fillStyle = 'text-muted'; ctx.font = '0.75em sans-serif'; ctx.textAlign = 'center';
  values.forEach((value, i) => ctx.fillText(String(value), i * step + step / 2, height - 4));
}

function Pad() {
  const pad = useCanvas();
  const last = useRef<[number, number] | null>(null);
  const onPointer = (event: PointerInputEvent) => {
    const at: [number, number] = [event.x, event.y];
    const from = last.current;
    if (event.phase === 'move' && from) {
      pad.append(ctx => {
        ctx.strokeStyle = 'accent'; ctx.lineWidth = 3; ctx.lineCap = 'round';
        ctx.beginPath(); ctx.moveTo(...from); ctx.lineTo(...at); ctx.stroke();
      });
    }
    last.current = event.phase === 'up' || event.phase === 'cancel' ? null : at;
  };
  return <canvas ref={pad} onPointer={onPointer} aria-label="Signature" className="h-40 rounded-xl border border-line bg-surface" />;
}

function Spinner() {
  const env = useEnv();
  const tick = (ctx: CanvasContext, { width, height, timeMs }: CanvasFrame) => {
    ctx.translate(width / 2, height / 2); ctx.rotate(timeMs / 600);
    ctx.strokeStyle = 'accent'; ctx.lineWidth = 4; ctx.lineCap = 'round';
    ctx.beginPath(); ctx.arc(0, 0, 16, 0, 1.5 * Math.PI); ctx.stroke();
  };
  const still = (ctx: CanvasContext, size: CanvasSize) => tick(ctx, { ...size, timeMs: 0, deltaMs: 0 });
  return <canvas paint={still} paintFrame={env.reducedMotion ? undefined : tick} frameRate={30} aria-label="Loading" className="size-12" />;
}

export function render() {
  const values = useLocal(weeks);
  return (
    <page className="p-4 gap-4">
      <canvas paint={(ctx, size) => drawBars(ctx, size, values.value)} aria-label="Sales by week" className="h-48" />
      <Pad />
      <Spinner />
    </page>
  );
}
```

`<canvas>` draws with the web's 2D context: thousands of marks, ink from a finger, a picture
computed from data, motion that springs and transitions cannot express. For a chart, use
`@liulidesign/charts`; for an icon or a fixed shape, `<vector>`.

A drawing is recorded in the View and painted natively. Theme colors resolve at paint, so a
light or dark switch recolours it without running your code again.

## The picture: `paint`

`paint={(ctx, size) => …}` records what the canvas shows. It runs when the component renders, when
the canvas is resized and when the system text size changes; a recording identical to the last
changes nothing. It never runs before the canvas has a size. `size` is the content box in px.

Coordinates are px from the content box's top-left, with no device-pixel bookkeeping. Each
call starts from the default state.

A canvas's `paint` runs with its component: give a heavy canvas a component of its own, so it does
not record again when an unrelated part of the page renders.

## Drawing from handlers: `useCanvas`

`useCanvas()` returns a handle; attach it with `ref` (a 2D `<canvas>` takes no other handle; a
`context="webgpu"` one takes `useElement()`, since its engine draws). Like a
`useElement()` handle it has `focus()`, `reveal()` and `box`. From a handler or a stream callback:

- `draw(paint)` replaces the picture;
- `append(paint)` adds to it, sending only the new calls.

Neither renders the page. Both throw in render, where the picture is the `paint` prop. On a canvas
that has left the page they do nothing. A canvas with a `paint` prop is redrawn from it on its next
render, which drops what was appended: when a stroke ends, keep it in a cell that `paint` draws
too.

Appending has no end: after many appends, or one that would pass a limit, what the canvas shows is
flattened into pixels at the device scale and the append draws on top. Flattened pixels keep their
colors through a light or dark switch and their size through a resize; a picture that must follow
the theme is drawn again with `draw`.

`await pad.toImage({ scale, type, quality })` writes the picture to a temporary PNG or JPEG and
resolves to its path, ready for `<image src>` or an upload. It waits for the images the drawing
uses, and rejects with `code: 'VIEW_CANVAS'` if one fails or the picture is not ready within 10
seconds. `scale` is device pixels per px, the device's by default; a JPEG is composed onto black, as on
the web.

## Motion: `paintFrame`

`paintFrame={(ctx, frame) => …}` records a whole picture once per presented frame while the page is
shown and the canvas is on screen. `frame` has the size plus:

- `timeMs`: this canvas's own time in milliseconds, 0 on its first frame, advancing only by frames
  delivered, so it pauses with the canvas and resumes where it stopped;
- `deltaMs`: the time since its previous frame, 0 on the first, at most 100; integrate a simulation
  with it.

Per frame, pending input is delivered first, then every animated canvas in tree order, then the
frame is presented. Frames never queue: a slow `paintFrame` skips a frame and `deltaMs` says so.
`frameRate` caps the rate, for a live chart that does not need 120 frames a second.

Removing `paintFrame` stops it. With a `paint` prop, `paint` shows whenever no frame runs; without
one, the last frame stays. Pausing is ordinary JSX: `paintFrame={playing ? tick : undefined}`.

Reduced motion is yours to decide: a game is content, a spinner decoration. Pass no `paintFrame` when
`env.reducedMotion` is set and let `paint` show the still picture, as the spinner above does.

Setting a `useLocal` cell from `paintFrame` renders the page: do it for events (a score, the end of a
run), not every frame. A still background under a moving foreground is two canvases, one over the
other, so a frame records only what moves.

## Fingers and pens

`multiPointer` with `onPointer` hears every finger on the canvas, told apart by `pointerId`. Keep
positions in a `useRef` and read them in `paintFrame`, which runs after the frame's input:

```tsx
import { useRef, type CanvasContext, type CanvasFrame } from '@lingxia/view';

type Finger = { x: number; y: number };

function draw(ctx: CanvasContext, frame: CanvasFrame, fingers: Map<number, Finger>) {
  ctx.clearRect(0, 0, frame.width, frame.height);
  ctx.fillStyle = 'chart-1';
  for (const { x, y } of fingers.values()) ctx.fillRect(x - 20, y - 20, 40, 40);
}

export function render() {
  const fingers = useRef(new Map<number, Finger>());
  return (
    <page>
      <canvas multiPointer aria-label="Game" className="h-80"
        onPointer={({ phase, pointerId, x, y }) => {
          if (phase === 'down' || phase === 'move') fingers.current.set(pointerId, { x, y });
          else if (phase === 'up' || phase === 'cancel') fingers.current.delete(pointerId);
        }}
        paintFrame={(ctx, frame) => draw(ctx, frame, fingers.current)} />
    </page>
  );
}
```

For ink, draw through `event.samples` on a `move` (every position since the last, with a pen's
`pressure`), not just its last point. A thumb pad at the screen edge loses to the system's edge
gestures; keep controls clear of the edges. `onPinch` zooms a canvas instead; it can't sit with
`multiPointer`.

## Keeping state

`useRef(initial)` is per component instance, kept across renders, and changing `.current` renders
nothing: the place for a pointer's last position, a simulation's particles, strokes in progress.
Keep what the page shows (a count, a result) in a `useLocal` cell.

## The context

The context is `CanvasRenderingContext2D` without what a recorded canvas cannot do. A member that
exists behaves as the standard says, defaults and errors included; a missing member is absent from
the types.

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

Extensions, all of them:

- theme roles as colors (`'accent'`, `'chart-1/40'`), which follow light and dark without a redraw;
- `drawImage(src, …)` and `createPattern(src, repetition)` also take an image path or URL, as
  `<image src>` does, and draw once it has loaded; an `ImageBitmap` or 2D `OffscreenCanvas` draws
  at once, as it is at the call;
- `points(xy, radius)`, `rects(xywh)` and `lines(xy)` draw many marks or a long polyline in one call;
- the size as the callback's second argument;
- `toImage` on the handle, in place of `toDataURL`;
- `currentColor`, the canvas element's text color, as the default fill and stroke, so a drawing
  that sets no color stays readable in dark mode.

There is no `ctx.canvas`: on the web its `width` is backing-store pixels, here it could only be
px, and the same expression meaning two numbers is worse than a missing member. `getImageData`
cannot exist: a recorded canvas reads no pixels back, and `toImage` writes the picture to a file
instead.

`filter` draws `blur()`, `opacity()` and `drop-shadow()` in absolute lengths; the color functions
(`grayscale()`, `brightness()` and the rest) are valid CSS the canvas ignores and reports.
`putImageData` writes one pixel per px, ignoring the transform, alpha, compositing and clips, as
the standard says.

A shadow or a filter draws each run of shapes through a layer, and shapes that overlap need a layer
each, as the standard draws them one at a time. A few shadowed shapes cost little; hundreds of
overlapping shadowed marks in `paintFrame` do not hold 60 frames a second on a phone. For those, draw
the shadow once as a shape of its own.

## Colors and fonts

`fillStyle`, `strokeStyle` and gradient stops take any CSS color (`'#f80'`, `'tomato'`,
`'rgb(0 0 0 / 50%)'`, `'oklch(70% 0.1 200)'`) or a theme color, `light-dark()` and `color-mix()`;
a mix of theme colors follows the appearance too. Gradients interpolate in sRGB, as on the web.

`font` takes the CSS shorthand: `'italic 600 15px Inter, sans-serif'`. `px` and `pt` are fixed;
`em`, `rem`, `%` and size keywords follow the canvas element's font size and so the system text
size. The default is `10px sans-serif`, as on the web: write labels in `em` so they grow with the
reader's setting. `measureText` measures with the font as it will draw. When a web font loads, `paint` runs again,
and text drawn through a handle is reshaped natively.

A color or font the canvas cannot take is ignored and the previous one stays, as the web ignores
it. In a development build it is reported once, as invalid or as valid CSS that is not supported;
a test fails on it.

## Errors and limits

A call throws where the standard throws, with the standard's error name and `code: 'VIEW_CANVAS'`: a
bad gradient stop is a `SyntaxError`, a negative radius an `IndexSizeError`, a wrong `drawImage`
argument count a `TypeError`. A call with a non-finite argument is ignored.

A drawing is bounded by the `canvas*` limits in [Limits and compatibility](limits-and-compatibility.md).
A `paint`, `paintFrame`, `draw` or `append` past one never throws: the canvas keeps its previous
picture and reports the limit once, which fails a test. A frame's drawings past `canvasWork` wait
for the next frame. An exception from your own code stops `paintFrame` until a render passes a new
one.

## WebGPU

`context="webgpu"` hands the canvas to your own engine. It takes no `paint` or `paintFrame`:
`onContext` receives the canvas and its size, and returns what ends the engine.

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

- **three.js**: import `three/webgpu`. Size it with `setDrawingBufferSize`, since the canvas has no `style`.
  For a large scene, `await renderer.compileAsync(scene, camera)` before the first frame.
- **PixiJS**: import `pixi.js/unsafe-eval` and create a `WebGPURenderer` with a small `DOMAdapter`;
  `components/pond/view.ts` in `examples/lingxia-game` is a complete one.
- `onResize` tells the engine its new `width`, `height` and `scale`. `maxScale` caps the scale, for a
  scene too heavy to draw at every device pixel.
- After a lost device, `onContext` runs again with a new canvas: build GPU objects there and keep the
  game's state outside it.
- `onPointer` hears the input, and elements laid over the canvas are ordinary View elements.

WebGPU needs Metal, Vulkan or Direct3D 12. Without one, `navigator.gpu?.requestAdapter()` resolves
null, also where the CPU draws the page: show a message and a way back.

## Accessibility

`aria-label` is required: a screen reader and a test see the canvas as one labeled image. For a
chart whose parts can be selected, lay real elements over the canvas for those parts.

## Testing

Under `view.environment({ still: true })`, `paintFrame` runs once at `timeMs` 0 and then only when the
test steps it: `await view.advanceFrames(count, deltaMs)` delivers `count` frames `deltaMs` apart
and resolves once the last is presented, so a test can check frame N exactly.

## From a WebView page

`<Canvas>` from `@lingxia/webview/react` takes the same `paint`, `paintFrame` and `frameRate`,
and a ref with `draw` and `append`, and hands them the same `CanvasContext`, so a draw function runs
unchanged in both renderers:

```tsx
// shared/draw.ts: typed against the context, not a renderer.
import type { CanvasContext, CanvasSize } from '@lingxia/webview'; // or '@lingxia/view'
export function drawBars(ctx: CanvasContext, size: CanvasSize, values: readonly number[]) { … }

// A WebView page.
import { Canvas } from '@lingxia/webview/react';
<Canvas aria-label="Sales by week" className="h-40" paint={(ctx, size) => drawBars(ctx, size, weeks)} />
```

The WebView canvas scales for the pixel ratio, repaints on a resize and an appearance change,
runs `paintFrame` with the same `timeMs` and `deltaMs` (at most 100 ms) and pauses it off screen. Its
context is the browser's 2D context behind a thin layer for the extensions: roles and `app.*` read
the page's `--lx-*` variables, `currentColor` is the default, `drawImage` and `createPattern` take a
source string, and `points`, `rects` and `lines` draw one path each. Members the View lacks, such as
`getImageData`, are not in the type. Pointer input is written per renderer (`onPointer` here,
pointer events there); the stroke-drawing function underneath is shared. `toImage` is the View's
only: a web canvas has no file to write. HTML pages without React use
`attachCanvas(element, { paint, paintFrame })` from `@lingxia/webview`.
