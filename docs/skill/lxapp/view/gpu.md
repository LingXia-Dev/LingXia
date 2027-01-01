# What needs a GPU

On a View page only these use the GPU itself. Where the CPU draws the page ([when](./cpu.md)) they degrade as
listed, and the page must handle it on every platform: a device's driver can fail too.

| | Without a GPU | In the page |
|---|---|---|
| Glass | drawn solid | nothing |
| WebGPU canvas, PixiJS, three | `requestAdapter()` resolves to null | a designed "not on this device" state with a way back; test with `refuseWebGPU` |
| `<video>` | fails with `E_NOT_SUPPORTED`; Android plays files, not pushed streams | `onError`: show `errorText(event.error)` or a poster |

## Glass

- What the framework opens and fills is glass by itself: menus, pickers, action sheets, alerts. What you place, or fill
  with your own content, is solid until you ask. Keep lists, forms and cards solid.
- Your own element: `glass-regular text-text` on a floating control, `glass-clear` over media, `glass-prominent
  text-on-accent` for the one primary action. Add no `bg-*`: it covers the glass (`VIEW_GLASS`).
- Liuli: `variant="glass"` or `"glass-prominent"` on `Button`, `IconButton`, `ButtonGroup`; `glass` on `TopBar`, `Dialog`,
  `Popover`, `SearchField`. In a glass `TopBar` leave out the buttons' `variant`.
- `glass-merge` on a parent `<view>` without glass or a background of its own joins neighboring glass controls.
- A device may draw any glass solid, as may the Runner's frame of it, and the CPU always does: check labels, focus and selection in both looks (`environment({ glass })` in a test).

## WebGPU canvas

- WebGPU follows the standard less a few listed gaps (no `importExternalTexture`, which `copyExternalImageToTexture` sources, at most 4 devices a page): `lingxia api WebGPUCanvas`.
- A WebGPU canvas's `ref` is `useElement()` (its `box`); `useCanvas()` is for 2D canvases only.
- `onContext` runs again with a new canvas after a device loss: rebuild GPU objects there and keep game state outside it. Test it with `loseDevice`.
- PixiJS on a WebGPU canvas: create `new WebGPURenderer()` and drive it from your own `requestAnimationFrame` loop with a minimal `DOMAdapter` (`createCanvas` as an `OffscreenCanvas`, `getCanvasRenderingContext2D`, which Text reads, `getNavigator`, `getFontFaceSet`, `fetch`, `getBaseUrl`), and import `pixi.js/unsafe-eval`. `Application` bundles the WebGL and Canvas renderers and `WebWorkerAdapter` bundles an XML parser, which adds about 150 KiB that never runs.
- three on a WebGPU canvas: `await renderer.compileAsync(scene, camera)` before the first frame builds the scene's pipelines off the page thread; shadow and post pipelines still build at the first render.

## Video

- `<video>` `autoPlay` and `muted` set only how a source starts; play, pause, seek (seconds), volume and speed go through `useVideo()` (a finished clip that comes back into view starts over with `autoPlay`, else waits at its start), whose calls and `error` use framework codes (`E_NETWORK`, `E_QUOTA` with reason `videoSessionLimit`, `E_NOT_SUPPORTED` without a GPU, …) with `recoverable` for `retry()`; to play a host-registered Rust pushed stream, call `page.videoStream({ provider, params, credentials })` in Logic and pass the returned `lx-stream://<id>` string to `<video src>` or `sources`.
  With `duration: null`, `live: true` means a live stream (show a badge, no scrubber) and `live: false` means the length is unknown. Disable seeking when `player.canSeek` is false.
