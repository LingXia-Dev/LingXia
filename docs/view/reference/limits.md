_Generated from the View schema (`schema.json`) and the compiler; do not edit._

# Limits

Page-wide bounds the runtime and the native decoder both enforce. Exceeding one fails the frame
(`VIEW_LIMIT`, `VIEW_LIST`, `VIEW_TEXT`, `VIEW_ANIMATION`), except the image budgets noted below.

| Limit | Value | Meaning |
| --- | --- | --- |
| `nodes` | 4096 | Nodes in one rendered frame, list rows included. |
| `depth` | 128 | Nesting depth of the rendered tree. |
| `selectOptions` | 64 | Options of one `<select>`. |
| `animationBytes` | 262144 (256 KiB) | Animation definitions per page, as UTF-8 JSON. |
| `itemKeyBytes` | 262144 (256 KiB) | All `itemKeys` of a page, as UTF-8 JSON. |
| `imageBytes` | 8388608 (8 MiB) | Encoded size of one image resource. |
| `sourceBytes` | 8192 (8 KiB) | Length of one image `src`. |
| `visibleImageBytes` | 67108864 (64 MiB) | Decoded image bytes one page paints at once; past it an image gets `onError` and a placeholder. |
| `transitionMs` | 10000 | Longest transition duration or delay, in milliseconds. |
| `evalBudgetMs` | 100 | CPU-time budget for one View render or callback. A render that finishes past it is kept and warned about (`VIEW_OVERRUN`); a callback past it keeps its effects. |
| `editorTextBytes` | 65536 (64 KiB) | Text one editor holds, as UTF-8. |
| `clipboardBytes` | 2097152 (2 MiB) | The text and the HTML of one `copy()`, each, and of an `onPaste` event, where a larger one is listed in `omitted`. |
| `transferFiles` | 64 | Files one paste or drop carries; the platform leaves the rest out and names `files` in `omitted`. |
| `textBytes` | 65536 (64 KiB) | Text of one node, as UTF-8; a `<text>` with `<span>` and `<link>` runs counts all of them together. |
| `identifierBytes` | 256 | One `key` or `data-testid`, as UTF-8. |
| `listRows` | 100000 | Rows one `<List>` holds. |
| `gridTracks` | 64 | Tracks one grid template expands to. |
| `vectorSourceBytes` | 262144 (256 KiB) | One `<vector>` source (paths, gradients, viewBox) as JSON. |
| `vectorPathBytes` | 131072 (128 KiB) | One path `d` string. |
| `vectorPathSegments` | 8192 | Segments of one path `d` (each move, line, curve and close; an arc may take several); past it the path fails at build when `d` is written out, at render otherwise. Split it into several paths. |
| `vectorPathWork` | 65536 | Path elements one `<vector>` draws, strokes outlined. |
| `vectorWork` | 131072 | Path elements all vectors of one frame draw. |
| `canvasOps` | 65536 | Commands one `<canvas>` drawing records; a `points` or `rects` call counts once. A `paint`, `paintFrame` or `draw` past any `canvas*` limit keeps the previous picture and reports `VIEW_CANVAS` once, never throwing; each limit bounds one `append`, since a chain past it is first flattened into pixels. |
| `canvasValues` | 262144 | Numbers one `<canvas>` drawing records, its commands and their arguments together. |
| `canvasMarks` | 65536 | Dots and rectangles the `points` and `rects` calls of one drawing add. |
| `canvasStyleBytes` | 4096 (4 KiB) | Distinct colors one drawing names, as UTF-8. |
| `canvasWork` | 524288 | Numbers all canvases of one frame draw; a drawing past it waits for the next frame. |
| `canvasSegments` | 4194304 | Line segments one `<canvas>` drawing flattens into, estimated at 4 device pixels per px before the renderer does it. |
| `canvasTextBytes` | 65536 (64 KiB) | Text one `<canvas>` drawing writes with `fillText` and `strokeText`, font families included, as UTF-8. |
| `canvasPixelBytes` | 16777216 (16 MiB) | Pixel bytes one `<canvas>` drawing puts with `putImageData` (4 a pixel), and the most one `ImageData` holds. |
| `dataAttributeBytes` | 65536 (64 KiB) | `data-*` props of a page, as UTF-8 JSON; automation reads them, nothing draws them. |
| `blurLayers` | 8 | Elements a frame draws with `blur-*`; past it further ones draw sharp. |
| `topLayer` | 16 | Dialogs and popovers open at once; a further one stays closed (`VIEW_BUDGET`) and fires no `onOpenChange`. |
| `dragSnapPoints` | 8 | Snap points one `drag` element declares in `dragSnapPoints`. |
| `webMessageBytes` | 65536 (64 KiB) | One `window.lingxia.postMessage` payload of a `<webview>` page, as UTF-8 JSON; past it the call throws in the web page. |
| `webMessageQueue` | 64 | Queued (`{ queue: true }`) messages of one `<webview>` waiting for `onMessage`; past it the oldest is dropped and `onError` reports `E_QUOTA` (`messageBacklogFull`) once. |
| `styleNumber` | 16384 | Largest length in px a style takes (sizes, spacing, insets, translations, line heights; negative where the style allows it); past it the render fails with `VIEW_STYLE_VALUE`. |
| `lineHeightMultiplier` | 4 | Largest unitless `lineHeight`, a multiple of the font size; a larger number is almost always meant as px, so it fails (build and render) and names `"<n>px"` or a `leading-*` class. |
| `timerMs` | 600000 | Longest `useTimer` `after` or `useEvery` interval, in milliseconds (ten minutes); a longer wait is a deadline: keep the time and read `useNow`, or wait in Logic. |
| `everyMs` | 100 | Shortest `useEvery` interval, and the least wait of an `after` started from a timer callback, in milliseconds; faster repetition is motion (`paintFrame`, `animate-*`). |
| `timers` | 64 | Timers pending at once on a page, `useEvery` included; the next `after` or `useEvery` throws `VIEW_TIMER`. |
| `timerRuns` | 1000 | Timer runs one `advance` or `advanceTime` step may make; past it the step fails with `VIEW_TIMER`. |
