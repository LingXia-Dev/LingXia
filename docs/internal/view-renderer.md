# View renderer

The native renderer behind View pages: wire decoding, View isolates, layout,
text, paint, interaction and the platform adapters. Authoring:
[view-authoring.md](view-authoring.md), [view-styling.md](view-styling.md);
motion: [view-animation.md](view-animation.md); colours and scales:
[theme.md](theme.md); bounds: [view-engine-limits.md](view-engine-limits.md).

Invariants:

- Native validation is independent of the JS runtime and re-checks every record.
- A render is a candidate; committed state changes only on commit.
- All geometry (hit testing, scroll, reach, chrome) runs in the shared core
  against the presented frame; adapters convert events and compute none.
- The host never calls adapter code while holding its own or the renderer's locks.

## Ownership

`lingxia-view` owns the wire contract, View isolates, candidate
transactions, layout, shaping, scene building, interaction policy, semantics
and CPU/GPU painting. It has no lxapp, route, page-stack or WebView dependency.
`lingxia-lxapp` owns page configuration, resource authority and Logic
bridging; the `lingxia` crate's GPU page layer binds lxapp pages to platform page
shells (creation, live registry, dispose-once leases, connection-generation
gate, worker key) and its per-platform FFI only marshals. Every page of an lxapp
renders natively exactly when its pages export `render`: the CLI reads the exports and writes
`"renderer": "gpu"` into the built `lxapp.json`, which the runtime reads; source manifests and page
configs name no renderer.

| Module | Owns |
| --- | --- |
| `protocol` | Wire decode/validation, generated ids, scale references |
| `animation` | Keyframe and transition timelines, wakeups ([view-animation.md](view-animation.md)) |
| `engine` | JS engine adapters and their capability list |
| `session` | Page sessions, the view host, lifecycle tickets, candidate prepare/commit, images, metrics |
| `layout` | Taffy styles, page root, virtual lists |
| `text` | Computed text style, Parley shaping, editing geometry, text scaling |
| `scene` | Node snapshots, display list, paint order, vectors, canvas drawings, shadows |
| `interaction` | Hit testing, scroll, reach, sliders, keyboard, pointer state |
| `semantics` | Composed control groups, accessibility projection, stable ids, role-contract check |
| `renderer` | CPU raster and wgpu/Vello presentation |
| `theme` | Runtime theme-pack resolution and scale/palette application ([theme.md](theme.md)) |
| `platform` | Adapter traits, host chrome colours; adapters live in their own crates (`lingxia-view-android`, `-apple`, `-harmony`, `-windows`) |

## Wire contract

`contracts/view/schema.json` is the single source for tags,
field ids, option enums, the CSS-named author style table (with the CSS
longhand each key accepts), element admission, wire admission (per-tag
children, content eligibility, required parent and fields, per-field tags) and
page limits. The `contracts/view/` generator writes every consumer's copy (see
[view-authoring.md](view-authoring.md#contract-package)); `--check` fails on
drift and a Rust test compares every compiled table with the schema. Field and
tag ids are dense; a bundle names them by number and runs only on a host of its
exact contract, so removing or reordering ids is allowed and moves the contract.

The schema `frame` section types what adapters receive (snapshot, semantics,
automation); it generates the Android Java and Apple Swift frame bindings.
`contracts/view/vectors/frame.json` holds real host output, re-recorded with
`LINGXIA_UPDATE_VECTORS=1 cargo test -p lingxia-view --lib every_message`; Rust
holds it to the schema, the Android JVM and Swift suites decode it, and the
JVM suite fails on any key the decoder never reads.

Property tests in `lingxia-view` lay out generated wire buffers (mostly
admitted) and require finite geometry with visible bounds inside the viewport; replay with
`LINGXIA_PROPERTY_SEED`/`LINGXIA_PROPERTY_CASES`. The `lingxia-view` fuzz crate holds cargo-fuzz
targets over the same generator, raw wire JSON, automation requests and the strict JSON
contracts; CI runs a 30 s fuzz smoke of them on every push and pull request, using the
nightly toolchain.

A buffer may stand on the one the host acknowledged (`wireAck`): a reused subtree goes as a
reference to its nodes there, and any other node written there before goes as a patch of its
record (its changed field pairs and the ids of the fields it lost), unless that is no smaller.
Native decodes a patch against that record: kept fields keep their decoded values (an
unchanged node shares them), a field it refused is decoded again from what was sent, and
admission and page budgets are checked again where the node now stands. A reusable subtree
cut from a buffer that patched any of its nodes is reused only by reference to that buffer;
otherwise it is written again. A class combination's change into another is diffed once per frame
pair and applied to every node making it.

Never trust that a field reached native through the runtime: decode bounds
strings, numbers, JSON payloads and tag applicability, so a bug or a
hand-written buffer in the isolate cannot corrupt layout or paint.

Module compatibility (the banner, `viewAbi`, `contract`) is specified in
[view-authoring.md](view-authoring.md#module-compatibility). Release hardening
must ship View scripts as built: a minifier would drop the unused wrapper
expression and rewrite the counted checkpoints.

## Engines

View runs on the platform's engine, as Logic does: JavaScriptCore on Apple,
JSVM on HarmonyOS, and QuickJS elsewhere, interpreted. The Cranelift baseline
JIT stays behind the off-by-default `quickjs-jit` feature: it measured no faster
than the interpreter on real pages, its machine code is never freed, and a JIT
bug takes the process down. With it on, a function is queued after 3000 calls
and compiled on the worker between frames, never inside one. A Windows host may pick JavaScriptCore instead
(`windows-jscore`, from `windows.jsEngine: jscore`), built from source, for
Logic and View together. `build.rs` sets the `view_engine` cfg and
`engine/mod.rs` names the engine in one place; the engine adapter's capability
list is the only source of its flags.

Neither system engine loads ES modules or stops running script through public
API, so every View file is a classic script
([view-authoring.md](view-authoring.md)) whose compiler-inserted checkpoints
read the page's abort flag. The budget watchdog sets the flag, and also
interrupts natively on QuickJS, on Windows JavaScriptCore, and on macOS with
`jscore-interrupt` (the Runner turns it on; apps opt in, as App Store review
can reject the private execution-time-limit SPI it uses; no effect on iOS).
Once the flag is set, every run of that page is `VIEW_TIMEOUT`.
JavaScriptCore has no public code cache, so every open compiles the source;
QuickJS keeps compiled scripts by source hash.

## Page open and the spare context

Each View worker (one engine runtime per app session) keeps at most one spare context, so
a page open does not pay for the runtime: every install (compatibility, dev globals,
canvas, timers, console, Intl, video), the hardening, the abort flag and host words, the
module host, and the chunks every page of the app has required so far (the runtime chunk,
1.4 MB in dev builds) have already run in it.

- The worker makes it as background work after a page opens, so it waits until that page
  has presented, and makes it only once a page has shown which chunks to run.
- The next page open takes it when its chunk build matches and the dev globals are the
  same; otherwise the spare is dropped and the page opens on a fresh context. A spare
  serves one page and is never shared: nothing but the chunks' own module code has run in it.
- The page's console sink is set when it takes the spare.
- A discarded page is left to the engine's own collector. Memory pressure collects and drops
  the spare (the platform callback on Android and HarmonyOS, a libdispatch
  memory-pressure source on iOS and macOS); a stopping worker drops it too.

## Host words

The runtime and the host share two 32-bit words (`__lingxiaHostWords`) instead of calls.
Word 0 marks what waits for a take: Logic requests, action errors, automation results,
overlay timers, a handler failure, picker results, a haptic, reveals, frame measures, key
commands, and whether a local update waits (that mark is exact: no call ever asks). The runtime sets a mark at every
queueing, inside microtasks too, and clears it in the take; the host skips a take whose mark
is clear, so an idle bridge step or input event makes no call for its takes. A mark left
set costs one take that finds nothing; a missing mark loses work, so a new queue the host
takes needs its own mark. Word 1 holds the last render's environment reads.

## What an event costs

A handler that ran is not a change. A click, a pointer, pinch or wheel report, a key command, a
context menu, a frame event (`onLayout`, `onVisibleChange`, `onSelectionChange`), a timer and an
answer from Logic draw a frame only if `ViewSession::wants_render` says that they left something
to show: a cell (the exact `LOCAL` mark), an uncontrolled control or editor, or a request the
host takes with a rendered frame (`reveal`, `measureFrames`). So runtime state that a render
reads and that is not in a cell must set `page.invalidated` when it changes, as the picker and a
popover do. A drawing or `requestAnimationFrame` asks for its frame without a render.

- Input may start a frame before it has run, so that the frame shows it
  (`Inner::start_for_input`). If nothing changed and nobody else wants that frame, it ends unbuilt,
  and asks again for what counted on it (`not_drawn`: an animation's wakeup).
- The frame that ran the input shows its change and says itself what is left, so one change is
  one frame, with Logic too.
- Code that answers nothing of what it left (after an `await`, in `setTimeout`, after
  `scheduler.yield()` or GPU work, in a handler that failed) is judged by the same marks once it
  ran (`Asked`, `Inner::run_input`). What it asks of Logic, or of the host without Logic,
  goes at once: a hidden page draws no frame that would send it.
- Other activations (editors, sliders, drags, snaps, the picker, the platform's own closes) draw
  whenever they return `true`: the control may have to come back to the value the page kept.

## Lifecycle and transactions

The session issues typed lifecycle tickets (page, surface, connection, commit).
Stale tickets are rejected rather than ignored silently. A render is a
candidate: `prepare` resolves and encodes without touching committed state;
`commit` adopts locals, callbacks and resources; `discard` drops it. Resources
(requests, streams, channels, leave guards) start only on commit and stop on
removal, reset or bridge replacement.

Failures classify into retryable rebuild, session reload and incompatible
module. A failed candidate keeps the committed frame and exposes a host Retry
that rebuilds in the same session. A page loads as soon as it is made, before a
platform has the view its recovery panel sits on, so a failure recorded while the
page is hidden is handed to `recovery` again at its first show; a reveal over a
panel that covers the page finishes at once, since no frame is coming. A field whose value the decoder refuses does not fail
the candidate: it is left off its node, which is ringed in red, and logged
once as an error. The View runtime does the same on the native engine for a
style value it refuses (`VIEW_STYLE_VALUE`, `VIEW_COLOR`, `VIEW_SHADOW`,
`VIEW_GRADIENT`): the property is left off, the node ringed and the message sent
to `console.error` once; in Node and `@lingxia/test` it still throws, so a test
fails on it. A broken buffer, a list or animation field, a record-level
check, an authoring error (a property the element does not take, an animation,
a misused theme step), or another throw in the page's JS still fails it. Execution timeouts poison the isolate:
input and scheduling stop until an explicit reload resets locals and rebinds
Logic through the current endpoint and generation.

Draining microtasks runs inside the render's budget on every engine: past
`evalBudgetMs` the frame is kept with `VIEW_OVERRUN`, and only `evalLimitMs`
interrupts the drain with `VIEW_TIMEOUT`. JS errors keep their message, code
and JSX trace (`at <tag> (file:line:col)`, `at Component (…)`) through the
engine boundary.

## Hot swap

Dev sessions only (`hot-swap`). A saved page module runs in the page's own isolate
when it was built against the dev chunk build (`chunkBuildId`) the isolate already
runs: `require` then finds the runtime in its cache, so the module replaces only the
page's code and every hook cell stays by reference. `Modules` keeps the module runner
the isolate booted with; `__lingxiaRequire` and the hardening are not touched.

- `__lingxiaHotSwap.begin()` records what the module may replace (the global
  object's own properties, the class table, fonts, source map, component-name
  numbering, the prepared candidate and pending updates) and each scope's signature
  from its cells. The module runs, then one trial render; `settle()` keeps it, and
  on a throw at load or render `rollback()` puts the record back, so the old module
  runs on as it was. The host draws the error over the page until a module swaps or
  loads, and reports it to the CLI. A load or render that runs out of time poisons
  the isolate; only then does the host load the new module afresh.
- Signatures: in dev builds the compiler stamps each component, custom hook and
  `render` with `__lxsig` (its keyed hook calls in order: hook, assigned name,
  `useLocal`'s initial value) and `__lxhooks` (the module-level custom hooks it
  calls, whose signatures join its own). A new cell records its component's
  signature. On the first render after a swap, a scope whose signature changed is
  fresh: neither it nor any scope inside it takes an old cell, so the old cells
  drop at commit and their resources are disposed once. A component the compiler
  did not stamp keeps its state.
- Until that render commits (`page.swap`), nothing the old module built stands in:
  no memo recall, no stable closures, no reused list rows.
- Timers, canvases, players, web views, channels and requests are the isolate's
  and stay with their cells; a `useEvery` kept takes the new callback at commit
  without a restart. The host keeps its armed wake and the measured boxes.
- A module with another runtime (another chunk build, or a page bundling its own)
  takes a new isolate: it starts with no state, timers or measurements, and a
  failure exchanges the old isolate back. Nothing crosses between isolates.

## Layout

- Taffy resolves percentages against the parent's content box; geometry
  beyond 1e12 logical or device units is rejected after layout.
- Flex basis is auto, a length or a percentage; growth never implies zero basis.
- `page` is the root that owns the safe area: padding absorbs insets and the
  keyboard (bottom = max(inset, keyboard)); scroll and list children fill it.
- Margins accept `auto`; insets apply to relative and absolute positioning;
  absolute children are out of flow and paint in z-index order within their
  stacking parent. `overflow: hidden` clips descendants and hit testing.
- `scrollAxis` selects one axis per scroll; virtual lists are vertical.
  Gestures transfer leftover distance only to ancestors on the same axis.
- Virtual lists measure windows natively and request rows by index. Row
  wrappers carry the semantic key; `itemKeys` is the ordered key inventory
  (unique, ≤256 bytes each, ≤256 KiB per page) that lets state follow
  reorders without calling offscreen factories. On the wire it goes as
  `[head, tail, ...keys]` against the roster of the buffer the host still
  holds, so an unchanged long list costs two numbers. Anchors move the window
  without rendering skipped rows. A move (a new `anchor` value or a `listScroll`
  request) holds until a frame that made it presents; one with `durationMs` glides,
  re-aimed each frame by its key until it lands. A list whose `anchor` prop aims
  at its end and that was at its end as last laid out stays there through any
  relayout (rows measured, grown or removed, a resize), however far the end
  moves either way and whatever offset the host still shows from older frames;
  a move not yet shown wins over that hold. The reader's scroll, a reveal (the
  page's `reveal(id)`, a focus the page moves, a reorder, a field or option the
  session brings into view) and a glide end it: each frame request names the
  regions the reader or a reveal moved that no presented frame shows yet, with
  whether each sits at the bottom of the frame shown last, and there the list
  stays where it was put unless that is its bottom, which holds the end again
  however far it has moved since; a frame composed without layout keeps the
  hold too. A glide holds the end after it lands only if it was going there,
  and it is over once the host no longer steps it (each request names the
  regions still gliding); a jump, a reveal, a snap or the reader's scroll ends
  it. A list's scroll in a frame carries its basis: how far measuring had
  moved the rows in all, under the host's offset and with the frame. Each
  request sends the basis of the host's offsets; a frame laid out from an
  older one moves the offset by the measuring since, and the host moves a
  scroll made since the request by what the frame's basis adds to its own, so
  a pipelined run applies a shift once. A frame also says whether it put the
  list somewhere: the hold loses to a scroll or a reveal made since, the
  page's own move only to a reveal.
- Scroll edge `reason` is `scroll` only for an edge change the reader made: the
  interaction core records, per region, the input revision of the reader's last
  move (input, automation, a key or assistive focus reveal, a snap settle toward
  a goal input set) and counts the region once a frame requested at or after
  that revision presents; every other change is `layout`.
- The interaction pins rows of a list outside its window (the row with the
  focus, a lifted `onReorder` row, the place a key move goes to): the window
  request carries them as `pinned`, and the unbuilt rows at each break in the
  built ones lay out as one spacer, `listGaps` in order. Reorder places on a list are row indices; a list's lift
  ends only when the lifted row's key leaves `from`.
- A scroll that is not a list keeps the first node it shows in place when layout
  above it changes, through the list's own row metrics (that node and its siblings are
  the rows), and one resting at its end stays there; at its start it has no
  anchor, as in CSS. A reveal in the same frame wins; the moved offset is held like
  a reveal's until the host has it.
- A frame whose records differ from the presented ones only in callback handles
  or `transform` is not laid out again (`RetainedLayout::rebind`): a scale or
  rotation is a paint affine at composition, and a translation shifts the
  subtree's boxes and own paint in one pass over the layout parents. A subtree
  holding an editor, scroll, slider or web view, a `contents` box, a snap area,
  or a scale to or from zero lays out again.
- System text scaling is a sampled `[authorSize, logicalSize]` curve applied once
  to font size, line height and letter spacing; fixed author heights stay fixed.
- System fonts split at the adapter. Core loads and names faces from the files or
  directories it is given and holds the generic-family defaults; each adapter
  discovers them (Android `fonts.xml`, CoreText, HarmonyOS font paths) and
  registers the result with the core. `language` is the
  shaping locale, so Han picks SC/TC/JP/KR faces.
- A theme's font files are registered per page under private names (`text/theme_fonts.rs`), so none can meet an
  `@font-face` or an installed font of its name, and over data the whole process shares. A push that changes them
  shapes text again and repaints canvases without running the View.

## Text

Computed text style inherits family, size, weight, style, line height (a CSS
multiplier recomputes per node; pixels inherit), letter spacing, alignment,
decoration, transform, white-space, word-break, overflow-wrap, text-wrap and
text-autospace. Shaping caches key on every input that changes glyphs, so on
autospace; the wrap style changes only lines and keys the kept lines and the
measure. parley counts a line's trailing gap in its width: `ShapedText` takes it off
in the measured extent, alignment, caret, selection and paint (`text/autospace.rs`,
`text/lines.rs`), so code that reads a line's width asks it, not parley. `lineClamp` and
`textOverflow: ellipsis` truncate during shaping; semantics keep the authored
string, and the element's `onLayout` report says `truncated` (a line past the limit
with no text on it does not count). Transforms (`uppercase` etc.) are paint-only.

## Paint

- Apply the app's glass look to frame commands after composing host chrome, and keep
  retained recipes intact: an accessibility change applies to the next frame. Count the
  rectangular tab bar's plain blur too. Only presented frames contribute timing samples. When
  separate renderer timings exist, exclude JS rebuild work and retain main-thread and render costs.
- Device eligibility for glass stays fixed for the run (`renderer/glass_gate.rs`).
  Timing samples affect only later launches. A glass capture that cannot fit beside the
  two outputs and its open groups uses its opaque theme fill. It returns with 1 MiB to spare.
  Charge each capture at its full size including margins, capped by the frame on each axis.
  Only the visible portion is allocated. Glass on a solid surface takes its solid look too.
  This decision changes frame paints and leaves the retained layout alone. Macs
  with Apple silicon show it, as do iPhones from the 11 (A13) and iPads from the A14. Any other
  computer must draw on a discrete GPU; an integrated one shows none. Any other phone must have
  shipped with Android 13 or run HarmonyOS, offer Vulkan 1.3, and have a large GPU: ten Mali
  cores, or an Adreno of the 7xx generation on whose class digit is 3 or more. One that does not
  say, a Maleoon included, shows none.
- While glass is on, a frame is missed when its CPU work, or its wait on a GPU still busy with
  earlier frames, passes both 20ms and the refresh. A launch where most of 90 consecutive glass
  frames miss is noted in the app's data folder; two in a row turn glass off from the next launch
  until the driver or the View version changes. iPhones, iPads and Apple silicon are not watched.
- A phone or tablet frame of the Runner shows what the simulated device would, by the same rules over
  the `hardware` its `devices.json` entry names: `machine` (Apple's `hw.machine`), or `gpu` (its
  name), `vulkan` (version), `gpuCores` (Mali's shader cores) and `launchApi` (the Android API level
  it shipped with). Changing the frame changes the look at once. A
  desktop frame, and any build without `devtool`, judges the computer. Frames drawn for a simulated
  device are not watched, and `solidBy` says `device`.
- Solid on such a device is the theme's fallback fill at the least opacity, from 96%, that its ink
  reads over, and a pressed Switch or Slider keeps an opaque knob that does not swell.
  Accessibility and a theme's `"glass": "solid"` keep the fill opaque.
- Where a page draws on the CPU (no `gpu` feature, or its own GPU surface failed:
  `Presenter::on_cpu`) glass is always solid and opaque, whatever other pages show, and is
  lowered to ordinary paints before a frame is prepared, so a page with no other backdrop
  stays off the compositor. A GPU keeps composing it, which costs less than drawing the page again.
- Reduced transparency and high contrast force solid immediately; power saving changes nothing.
- Glass on other glass samples nothing (`ResolvedGlassMaterial::on_glass`): a wash of its ink, or an
  opaque fill for prominent, whose label then does not bound the outer surface. Shapes of one
  `glass-merge` are a single surface, not nested.
- Glass over a live `<webview>` looks at the page's canvas there: the web view's pixels are the
  system's.
- A surface samples the page without a whole-surface pass of its own unless something still
  undrawn lies beneath it, so separate cards share one.
- The frame report (`lxdev page frame`) says under `glass` what is drawn: `page` and `bar` are the
  highest tier in each, or `null` without glass, as for a rectangular bar's plain blur; `solidBy`
  gives the reason (`cpu`, `accessibility`, `theme`, `test`, `device` or `size`). It reports `size` when fitting turns
  either tier solid, even if the other stays glass. The session fits them together. The compositor
  keeps the solid fill even when a lease failure forces a whole-frame retry. GPU stats count what it drew in `glassModeCounts`
  (solid, liquid). `glassPassUs` measures CPU time
  encoding the liquid shader pass. Its command buffer precedes the next draw
  or copy in the same submit. Settle pending content before a backdrop reads it.
  Submit each Vello draw before another draw can overwrite shared uploads.
- Coalesce edge fades along the scroll axis per viewport and side before the first bar. Keep the
  largest coverage and strongest requested separation within each top layer. The fade takes the
  nearest solid background the scroll sits on, else the canvas. A scroll over a picture or video
  that covers it has no fade.
- A press lights only the glass it lands on (`scene::glass::pressed`), stays while held and fades after
  the finger lifts or drags away; it never lights a neighbour in the same pass or on the page.
- A held slider or switch thumb is a lens (`ResolvedGlassMaterial::lens`), not a pane: the page under it
  stays sharp and untinted, drawn in towards the rim. At rest the thumb is an opaque capsule.
- Glass follows the page's appearance and never turns with what is under it, as on iOS 27. The neutral
  recipes are measured from the system's `glassEffect` on a device: `regular` lays 52% white in light
  and 40% `#505050` in dark over the page, `clear` 10% white in both.
- Under light ink the glass is held to a luminance, not to a value per channel, so a saturated page
  keeps its hue. `regular` holds its strongest text to 4.5:1 and muted text and icons to 3:1, so dark
  glass over a bright page is darker than the system's; `prominent` holds all text to 4.5:1 and `clear`
  everything to 3:1, for bold labels. A tab bar holds its items' `text` to 4.5:1, not the selected
  item's accent.
- Glass whose tint is opaque (`prominent`) captures and blurs nothing.
- One display list feeds CPU and GPU backends; tests compare their pixels.
- The CPU renderer is the crate's own (`renderer/raster`); `vello_gpu` and glifo
  link only with the `gpu` feature. `vello_cpu` draws what needs strokes, blend
  modes, masks and clip layers: `<canvas>` drawings (`canvas_raster`), on every
  renderer since flattening and `toImage` raster on the CPU, and SVG images
  (`svg_raster`). Nothing else may use it: page paint goes through the raster, a
  host's own vector art through `svg_raster`. The per-pixel steps of SVG filters
  use the raster's blur and pixel arithmetic, not copies.
  `Pixmap` comes from `vello_common`, shared with `vello_gpu`. In the raster, only `paint.rs` and `backend.rs`
  read the display list; the pixel layer below them does not.
- Opacity composites a node and its subtree as one group.
- Borders paint as one outer-minus-inner path; unequal widths give elliptical
  inner corners shared with scroll clips and hit geometry.
- Outer shadows follow CSS spread geometry, knock out the owner and never
  change layout, hit bounds or scroll extent. They and a ring's outer bands paint
  outside the clip an editor or a control draws its content within. Up to eight layers. A blurred
  mask past 4096 px a side, 4 Mpx or the frame's remaining `shadowMaskBytes`
  rasterises at a coarser scale and is stretched over the whole shadow. The CPU raster
  keeps an upright shadow's rows through its corners, worked out once, within 4 MB
  for every shadow, oldest first out.
- Gradients (linear, radial, conic) paint through one brush and paint transform on all backends.
- Backdrop blur/saturation is bounded (blur ≤ 64, saturation ≤ 16).
- Vector paths may carry an SVG transform and url(#id) gradient paint. ≤32 paths,
  16,384 elements per vector, 32,768 per frame, coordinates checked before and
  after the viewBox transform; `non-scaling-stroke` expands strokes after it.
- A `<canvas>` record carries only its canvas id. Drawings (a Float64Array op
  stream plus colour and text tables, op codes shared with the runtime's recorder;
  a fixed colour rides inline as packed RGBA, only theme colours, `light-dark()` and
  live `color-mix()` use the table)
  queue beside the frame; `session::canvas` takes them at each prepare, against the
  records being committed or, on a frame that does not render, the shown ones. A
  `pad.draw`/`append` from a handler and a `paintFrame` run therefore patch
  `Paint::Canvas` in the retained layout (`with_canvases`) with no View render and no
  layout. `paint` runs in the runtime on render and on the element's own layout event, so a
  resize repaints without a render. A drawing for a canvas not in those records
  waits for the next commit, which shows or silently drops it. Ids are never reused in
  an isolate.
- `Renderer.canvases` keeps each id's `Drawing`: a chain of decoded chunks behind
  `Arc`s with one colour table, so `append` decodes only its own stream. Limits
  (ops, values, marks, colours, text, pixels, flattened segments) bound the chain
  since its last flatten. An append past a limit, or a chain of 256 chunks, first
  flattens what the canvas shows: `rasterize_canvas` (CPU) at the content box ×
  device scale with the inks the node resolves now, kept as one `Item::Raster`
  chunk the append then decodes on. The raster keeps its colours through an
  appearance change and its pixel size, anchored at the origin, through a resize.
  A flatten needs this frame's layout and every image the chain draws bound or
  failed: in a render frame, or while one loads, the drawing waits in
  `canvas_deferred` (with every later one for that canvas) and lands once the frame's
  layout is retained. A refused drawing keeps the previous picture and is logged once
  per message, silently once 256 distinct messages are kept.
- Each chunk keeps the stream it decoded from; when a font registers or the theme's change, drawings with
  text decode again from their streams (after any raster), so handle canvases
  reshape without the runtime.
  Build resolves `Inks` (colours and gradients, stops in sRGB) per appearance; text
  is shaped and outlined at decode with the renderer's fonts, an `em`/`rem`/`%` font
  size resolved there against the element's font size through the text scale (the
  runtime resends such a drawing on every paint, since only native knows the size); images join the display list's
  sources and paint once bound. Paths are in content-box points; transforms are
  bounded (scale ≤ 1e4, shift ≤ 1e7) and segments are estimated before flattening.
- A `Path2D` is sent once per version as `PATH` (user space, `addPath` parts as
  `SET_TRANSFORM` inside) into a per-stream path table; `FILL_PATH`/`STROKE_PATH`/
  `CLIP_PATH` name it by index under the current transform. `RESET` drops the
  stream's items, or appends an unbounded clear when appending. `TEXT_STYLE` carries
  spacing (px/em/rem), kerning, stretch and caps into the shaper.
- `measureText` is a synchronous native call (`__lingxiaCanvasMeasure`) into a
  `Measurer` that owns a clone of the page's fonts and shapes through the same
  `shape_canvas` as `fillText`, cached per resolved font and string. Its `em` base
  is the canvas's last decoded one; when a drawing decodes with another base, or a
  font registers, native calls `__lingxiaCanvasRepaint` so `paint` measures again.
- Both rasterizers walk a drawing through `paint_common::paint_canvas!`. Canvas
  clips are clip paths, not layers, and `clearRect` is a destination-out fill, so a
  clear reaches everything drawn before; a drawing that clears or composes paints in
  a layer of its own on the GPU. A composite marks its items (`Item::Composite`);
  each run of them is one blend layer bounded to the run's box, split where an item
  overlaps an earlier one (except `destination-out`, exact when grouped); modes that
  reach the whole canvas (`source-in`, `copy`, …) take one canvas-sized layer per item.
- Shadow and `filter` mark their items too (`Item::Effects`); a run shares one stack
  of filter layers (vello's one-primitive filters: shadow and `drop-shadow` as
  `DropShadow`, `blur` as Gaussian, `opacity` as layer opacity) when its items, grown
  by the effect's reach, do not overlap. Layers are pushed under the base transform
  only, so offsets and deviations are canvas points. A filter layer shifts its content
  off negative coordinates and clip paths already open would shift with it (shadow cut
  on the left and top), so a run with effects turns them into clip layers. vello has no colour matrix, so
  `brightness`, `grayscale` and the like are refused in the runtime.
- A pattern is an image paint with repeat or pad extend per axis, clipped to the
  image band on a non-repeating axis. `putImageData` (`Item::Pixels`) draws in a
  `Copy` layer under the base transform with the open clips popped and re-pushed.
  Canvas bitmaps join `DisplayList::bitmaps` so the GPU uploads them.
- `toImage`: the runtime holds a request while its canvas has drawings queued, then
  calls `__lingxiaCanvasToImage`. Once a frame's layout is retained, it answers waiting
  requests whose canvas is retained with all its image sources bound (rejecting on a
  failed one; a canvas in the records but not yet retained waits)
  by rasterising the shown drawing on the CPU, encoding PNG or JPEG over black, and
  handing the bytes to the adapter's `picture_writer` (the host writes under the
  lxapp's temp dir and quota); `__lingxiaCanvasPicture` settles the promise before
  the next frame's render, since state set during a frame is swallowed by its commit.
  A request still waiting after 10 s rejects; while any waits, the host keeps one
  poll armed. Hiding the page rejects them and refuses new ones until a frame runs.
  Requests and answers go with their isolate when a dev swap takes a new one. A page without Logic
  asks the next frame itself when a frame leaves local state or a drawing pending.
- Clips may carry an affine; rotated subtrees clip and hit-test their true shape.
- `<video>` players live in `renderer/video` for both backends. On the GPU a frame is
  a texture. On the CPU (Android) the player renders into its own platform layer under
  the page, placed at the picture's device-pixel bounding box, and the frame clears the
  picture's box once the layer shows a frame: opacity, blur, masks and transforms do
  not reach the video's pixels, and a player drawn in two boxes shows in the larger.
  Imported textures belong to the device that created them. Binding checks that device
  even on a paused frame. A device reset drops its imported frames, including stills,
  but keeps saved playback positions and native layers. A new frame restores the picture.
  A video composition plan holds textures for a particular target and whole draw.
  Trimming transient allocations drops the plan and keeps the placement for rebuilding it.
  Releasing or resizing the target drops both.
- On Windows the player's own thread draws each frame into a D3D11 texture the renderer's D3D12
  device shares, since the system call that draws it blocks for milliseconds. Fences order the
  two; a texture is drawn into again only once the renderer's queue is past it. Without D3D12
  sharing, frames are copied through memory on the renderer's thread.
- On software GPU adapters, skip video-only refreshes while the presenter's previous
  video work is pending. Each tick polls without waiting and picks up the newest frames
  once the queue callback runs. Page revisions bypass this check.
- A playing player once drawn that its page's frames draw without for 100 ms parks (paused,
  reason `parked`, last frame kept) and plays on at the first frame that draws it again. One that
  had finished starts over there instead, whether its player stayed open or closed, and after its
  page hid too.

GPU presenters on one device share one GPU context; caches stay per presenter.
A presenter holds at least two in-flight targets: presenting a revision must not be
invalidated by a later prepare (depth-2 pipelining prepares the next frame while
one waits for its vsync).
A frame drawn over an earlier one redraws only what changed: `damage_since` diffs
the two display lists into at most three device boxes, takes in whole any backdrop
or blur a box touches (they read pixels around them), and gives up past 60% of the
frame. The CPU raster draws inside the boxes over the page's kept pixels; Android
locks the whole window buffer and, by the frame each buffer last held, copies only
the union of what changed since. Windows and Apple get a BGRA `Change` of the damage box,
laid over the frame their window keeps (an `IOSurface` that is not the shown one first copies
what it missed from it); a change rests on the frame before it, so once a window misses one
`Following` has the next sent whole.
The CPU raster keeps each page's filtered backdrops (`BackdropKey`, at most a quarter
of the frame's bytes), so for it `damage_since` leaves out a backdrop whose push lies
among the unchanged leading paints: nothing beneath changed and the kept one is placed.
`Transform` paints are no steps of the diff, and a key's `beneath` holds a transform only
where a paint is placed by it: an animating node sets and restores its own, which moves
nothing. A key covers the commands before the backdrop's own paint (`Layer::Backdrop::paint`)
and only the images drawn there. A backdrop no damage box reaches keeps its image under
its new key; images of keys the frame no longer uses are dropped. A kept backdrop gone
by then cannot be filtered inside a box, whose outside holds the earlier frame: that
frame is drawn whole. A hidden page drops its pixels but keeps its list and backdrops,
so its next window is drawn whole without filtering again. A kept backdrop covering at
least 512×512 device pixels is placed through a device-pixel copy of its stretched
image (`Resampled`), filled on the first hit and read after; the copies share a budget
of two frames, least recently used first out.
On the GPU each target slot keeps the list it last drew, into its target or its
composited output, and the next frame in that slot diffs against it: each box is
filled with the page background and drawn clipped, paints outside every box are not
encoded, and a backdrop no box touches is skipped. Each output also records which groups
were flattened or drawn solid, including on a retry. A different set forces a whole redraw,
even with an unchanged list. Composition reserves a full output for the other slot from
the first frame. GPU groups use their final bounds, including reads by nested backdrops.
An opaque backdrop without a nested backdrop can filter in place at a backdrop root.
The CPU raster keeps whole frames for isolated groups.
See-through frames, captures and direct-path frames that animate (the kept bottom
segment covers those) draw whole.
While a page animates over a static bottom segment, the presenter keeps that segment
rendered as one surface-sized texture (8.5 MB at 1080x1962). It counts against the
page's budget only while visible and animating, and the presenter drops it when the
page hides or the system reports memory pressure.
A driver crash during pipeline compilation cannot be caught: the renderer's driver sentinel
records the adapter (backend, ids, driver, renderer release) before its device opens and clears it
after the first GPU frame presents. An adapter two starts in a row left on record, or one with a
known-crashing driver, is refused; one start is no proof, for a driver that is being updated fails
once. `Devices::device` is the one place that asks: it takes the next graphics card that fits the
window, and that one serves WebGPU too. With none left the page draws on the CPU renderer, and the
window never gets a surface: a software adapter such as WARP takes seconds per page frame. It draws
only where it was the first choice.
wgpu still asks a refused driver what it can do when it lists the adapters, and the terminal's own
GPU code chooses for itself. Android and HarmonyOS supply only the
store and report when the surface hides and shows, so a process killed in the background
is not taken for a driver crash. There two such starts count only within a day.
A macOS, iOS or Windows process ends on probation for many other reasons, so there
`sentinel/fault.rs` counts only a fault of the render thread, which its fault handler marks before
it hands the fault on to the handler installed before it. Missed are faults on another thread
(a driver's own compiler threads, overlays, videos, WebGPU, the terminal), a stack overflow, on
Windows `__fastfail` and heap corruption, and a crash reporter that installs itself later and does
not hand on. A new build of the app, and on Apple a new system, starts a new record.
`env.renderer.fallback` is `"driver"` while a blocked adapter is in effect.
On Android and HarmonyOS the GPU path needs WebGL2 downlevel limits and 4096 px textures; pipelines bind
at most 5 sampled textures, 1 sampler and 1 uniform per stage, in 4 bind groups, with no
storage buffers or compute. A device below that renders on the CPU.
Lock order is presenter registry → context → renderer registry → scene
renderer. Never call host code while holding these locks.

## Interaction and semantics

All hit testing, scrolling, reach, slider stepping and keyboard navigation
run in the shared core against the presented frame. Adapters
convert OS events and report pointer state; they compute no geometry.

- Dispatch uses committed handles; a handle from a discarded or superseded
  candidate is dead. Queued clicks rebind to a new frame only when the whole
  control snapshot except its handle is unchanged.
- State styles are paint-only deltas: `focusStyle` (editors), `pressedStyle`
  (buttons, checkboxes, switches, radios) and `hoverStyle`, which the runtime
  emits only for fine pointers. `pointer` is part of the environment.
- Switches, checkboxes and radios paint their own press state on the drawn
  indicator and never get the platform overlay, which would fill their padded touch box.
- Buttons and checkboxes may compose noninteractive content. They form one
  semantic node; its name is the explicit label or else the descendant text
  and image alternatives in order. Controls nested in a composed control stay their own nodes and targets; a scroll or list inside one is rejected.
- Image `alt=""` marks decoration; omitted alt keeps the image exposed.
- `semantics::contract::check` reports what a page left out of its role contracts: names,
  composite items and owners, required states, one choice per tab list, twin siblings, and
  one Tab stop per composite. Role behaviour itself (arrows, RTL, Escape, focus return) is the
  engine's and is not checked there. `dev` builds run it on each new commit and log each
  violation once as `VIEW_A11Y <rule>`, naming the element by tag, test id and text, then where
  it was written and the three nearest components (`page.tsx:5:3 in Card (page.tsx:9:3)`): the
  runtime sends that chain as `sourceLocation` on judged elements only where the dev compiler
  recorded `__loc`, so release builds send none. A dialog's or popover's panel and a two-thumb
  slider's group and thumbs take the place of the element they were made from; an element with
  no place is named by its identity. Release builds never run the check.
- Editor focus survives reorder by token; disable, removal and reset end it.
- An editor's `<span>` runs style its value and nothing else: the value is the source, text
  services, accessibility and every offset see it, and the paragraph is built from the runs
  only when they spell it (else it draws plain). Typing shows before Logic re-renders, so
  `apply_values` carries Logic's runs through each change the editor sent since Logic's value
  (the run holding a change takes it; at a boundary the run before) until Logic's own runs
  arrive; a batch that changed the text in two places draws plain for that frame.
- Hidden shorthand: `apply_values` marks a group revealed (`shorthandGroup` gains a third
  element, refused from the wire) when the focused selection touches it, and `needs_layout`
  relayouts when that set differs from the drawn one, so a reveal lands in the frame the caret
  moved. The paragraph leaves hidden runs out; `ShownMap` maps source offsets to drawn bytes and
  back, a hidden stretch taking the side of the cursor's affinity, so a caret never rests inside
  hidden text. Offsets, events and the accessible value stay the source; caret and IME rects are
  what is drawn. A boundary keystroke goes to the run before unless that run is shorthand.
- The core binds a fresh physical Space (Shift allowed) to the focused editor's identity and edit
  token. Consume repeats and ignore later modifier changes. Release once on up, focus loss, hide,
  native menu or dialog, removal or loss of the binding. Keep a still-down key spent until up.
  Reports carry the element's identity: the newest View's callback hears them, else the last one that
  listed Space, kept until it has heard its end (an `onPointer` press likewise). An editor that came
  back during a hold leaves the end to the one before it. Closing the page
  discards it. Ending a key leaves any pointer gesture alone. Where a window can lose the keyboard
  under a moving finger (iPad, HarmonyOS), that ends the key and a mouse button's press only.
- Middle goes straight to `Report` on the innermost `middleButton` observer, skipping other controls
  and leaving WebViews alone. No observer means no effect. Bypass the gesture machine, focus, taps
  and axis checks. The first mouse button excludes the other until release. Middle suppresses hover,
  preserves wheel input and survives pen takeover. Respect `multiPointer` for simultaneous fingers.
  Carry the button through cancellation. Touch, pen and hover crossings always report `primary`.
- Pointers, pinch and wheel: the core owns the table of pointers that are down and every rule
  about a later finger (`interaction/view/pointers.rs`); adapters forward every pointer with the
  platform's id, its age and its coalesced samples, and never cancel on a second finger. The core
  assigns page ids. An `onPointer` report is never a recognised gesture; a `pointerHold` hold
  is (the long-press timer, as for a menu), and a menu's or selection's long press ends the
  report with `cancel`.
- `<button repeat>`: the core recognises the hold on the long-press timer and dispatches one press
  plus a start; the cadence after that is a View timer (`press.js` on the timers clock, found by
  the `onClick` handle since native and JS identities differ), so no adapter knows about it. The
  core sends the stop on release, cancel, sliding off and losing the press; the View also stops
  when a commit drops the button's `onClick`.
- Pen down cancels touch reports and gestures before becoming primary. Both events use
  the pen's stamp, and each cancel uses the kind saved at down. A pen never pinches.
  A touch suppressed at down or interrupted by the pen stays out of the pointer table
  until a fresh down. Only reports on the same `multiPointer` element survive together.
  On takeover stop flings, pause queued and running snaps until the last contact lifts,
  and cancel the finger's pull without refreshing.
  A lone pen follows normal element and host gesture rules. On overlap, keep both axes
  until the last pen and palm lift or cancel, even when a native pull already took the finger.
- `onPointer` is one finger and `onPinch` two or more: a pinch ends below two fingers and the
  finger left owns its gesture, reporting from its first move past the slop. A pinch's scales are lossless from where the second
  finger landed.
- Every started report ends exactly once (`up`, `end` or `cancel`), an interrupted wheel with
  `end`. One `move` per stream (element and pointer, pinch, wheel) waits in the host and folds
  newer ones in; any other phase sends what waits first.
- Ctrl (and Cmd on Apple) + wheel is classified in the core, once per wheel gesture. Wheel
  gestures end 150 ms after their last event, phases or not.
- A trackpad swipe (`precise`, never a notch) is latched by its first movement to the innermost of
  a scroll that can still move that way, an `onWheel` element and a `drag` element on its axis;
  hand-off happens only at the next swipe. On a `drag` element the first momentum event releases
  it with the swipe's speed as the fling and the rest of the momentum is swallowed; without
  momentum the idle end releases it with no fling. Windows has no phases: a wheel stream that
  starts while the precision touchpad reports fingers (its raw HID input) is one swipe, inertia
  included (`Began`, then `Changed`). Fractions of a notch alone do not make a swipe: a
  high-resolution mouse wheel sends them too.
- `can_scroll_*_at` answers for anything that keeps movement: scrolls, `onWheel` and `onPointer`
  elements on the axis (`pointerAxis="none"` keeps none), an active pinch. Host back swipes and
  pull to refresh ask it.

## Images

Loads are asynchronous and cancellable. Identity is `(src, retryKey)`; the session
owns settled outcomes and delivers `onLoad`/`onError` once per identity, after
presentation. Obsolete tokens cancel queued and running loads. Resource authority and
byte caches stay in lxapp; a `data:image/…` source is decoded there with no authority, since it names no resource. SVG is parsed by usvg and drawn on vello_cpu, with text, fonts and `<image>` hrefs disabled, and follows the box upward too.
`svg::parse` is the only way to usvg for bytes we do not ship, the Windows shell's icons included: it refuses a
document nested deeper than its limit, or one that outgrows a budget as its references are followed and its paths stroked.
`svg::Picture` is the only way to draw them: it refuses a shape that begins 2^28 pixels above its canvas and reaches it, on which the rasterizer panics. Before
anything is drawn, `svg/budget.rs` counts the memory and the work the drawing takes (every layer, pattern tile, mask, clip path and filter result, in pictures inside filters too).
One past a limit is drawn smaller as a whole, down to 256 pixels on the longer side, and refused only if that is still too much; its natural size and its box stay.
The rasterizer counts again as it draws (`svg_raster::Budget`: dashes, curve lines, offscreen pixels); work a small file can multiply must be charged there too. Past it the picture is drawn once more at 256 pixels.
An SVG that takes 32 MB or more, or about half a second, to draw goes to a thread of its own, one at a time, so two of them never add up and other images do not wait. Decodes are sized to the painted box (half-octave steps per
side; only growth re-requests; an unsized `<image>` whose picture's size is not known
yet has no box, so it decodes whole and that decode gives the size, which relays the
page out without a View render) and shared through one process LRU (`decodedImageBytes`,
keyed by content hash and size) that evicts, never errors. A page binds at most
`visibleImageBytes` of painted sources; past it a source gets `onError` and a
placeholder. Both schema limits are ~5% and ~3% of a 2 GB device. On Android the
image provider calls the facade's image loader, keyed by the page's token; dropping a handle
drops its future and transport. Bytes never cross JNI.

The LRU also remembers, per worker scope (one app session), which content each `src` last
decoded from. A page's frame binds the painted sources that index already holds decoded for
their box before any bytes are fetched, so a page pushed onto one that shows the same images
opens with them drawn, transition cover included. It is a first-frame hint only: the load
still runs, rebinds the pixels its bytes decode to, and delivers `onLoad` as usual; a source
whose content changed shows the old pixels until then. Memory pressure (the hook that drops
spare contexts) clears the LRU and the index; pages keep what they bind.

## Platform adapters

The `platform` module defines what a platform supplies: a presenter (prepare on
the View worker, present on the main thread), a frame scheduler (vsync),
main-thread posting (post, delayed post), the environment, images,
an accessibility sink, the input method, feedback, host events and a clock.
The session's view host drives a page through them: it owns the View worker
queue (one isolate per app session), frame sequencing, dispatch,
images, the Logic bridge, the bootstrap deadline, recovery and caret blink.
Adapters convert OS events into host calls and execute typed effects; the host
never calls the adapter while holding its locks. Its tests use a fake adapter.

A platform also supplies window overlay surfaces (`WindowOverlays`): a
transparent View page over one window, above every LingXia surface in it and
below the system viewers, with an input pass-through/block toggle and a focus
toggle. The overlay knows nothing of its page; Rust is that page's Logic. The
window feedback layer (`lx.ui.toast` and its dialogs, `lingxia::feedback`) is
one user; its page is built by `node crates/lingxia/feedback/build.mjs`. On
macOS and Windows the media preview (`lx.media.preview`, `lingxia::preview`) is
the other: a presenter `lingxia-platform` calls in place of the platform's
viewer, one session at a time, its page built by
`node crates/lingxia/preview/build.mjs`. An overlay page loads only the live
preview's items (`lx-preview:<session>/<index>`): Logic resolved their paths and
checked their URLs, and a remote picture goes through the lxapp's HTTP store.
Budget: the first feedback of a session is visible within 200 ms of the Logic
call; every later one takes at most one frame and creates no window. So a closed
layer is hidden, not destroyed, and released on background or memory pressure.
An overlay's frames are see-through (`DisplayList::set_see_through`): no frame
fill, a surface that composites with alpha, and no kept opaque bases.
Its glass cannot see the window beneath in its own frame, so a dialog's sheet names
the page under it (`renderer::beneath`) and samples that page's last on-screen
texture on the shared device, drawing again whenever that page shows a new frame. Where
the page fills only part of the overlay (a card with a toolbar, a window clear of a
display cutout) the host says which
(`beneath::place`). With no such texture (a WebView page, the CPU,
another device, another size) the glass is solid and fully opaque.
A dialog left open over a page switch (`LxApp::tell_page_shown`) looks at the new page once that has
a frame, and until then at the old one, which is not trimmed meanwhile. A host reports the place again
whenever the page or its window moves.

Pages of one `appId:session` share a worker by key, so nothing slow runs on it:
decode and CPU raster use process pools (a newer CPU frame replaces one not
started), GPU attach its own thread, and a page whose attach is pending
declines frames.

A new platform needs the adapter traits, text scaling and insets in the
environment, and `renderer` frames.

### Android

`lingxia-view-android` implements the traits over the Java GPU platform class
(vsync, posts, presentation, IME, accessibility, feedback chrome) and exposes
host calls as JNI natives on the Java GPU view. Java converts events and draws
chrome; chrome geometry comes from the core's interaction module over the snapshot node.
Pages present on Vulkan; a device without Vulkan, or whose driver the sentinel blocks, fails
the attach and draws on the CPU.

Android hides a kept layer through its SurfaceControl and also moves it off
screen (SurfaceView ignores alpha). The move alone is not enough: a node
outside the window may never report its new position, and the layer stays
under the current page, where any reveal, slide or pull-to-refresh exposes it.
It reports the kept page's insets as they will be when shown.

A covered push or pop (API 29+) stages the incoming page as soon as its view
exists: attached under the page shown, active, its layer hidden and off screen,
asking for no reveal and holding no window draw. Its layout, surface and first
frame then run while the outgoing page is copied for the cover; the navigation
reveals it as usual. A kept page is staged where it is and measured, like any
kept page, as it will be shown; a superseded or failed navigation pauses its
staged page and takes a new one out of the window again.

### Apple

`lingxia-view-apple` implements the adapter traits over UIKit/AppKit (`CAMetalLayer` presentation,
display-link vsync, native IME/text editing, accessibility, and host chrome); the Swift side is
reached through the `swift-bridge` FFI in the `lingxia` crate's Apple bridge.
When a page leaves its window, Apple trims transient targets and parks the surface at 1×1 while
retaining scene and image caches.
CPU frames are written into `IOSurface`s the layer shows, only where a frame changed.

### HarmonyOS

`lingxia-view-harmony` implements the adapter traits over OHOS N-API and ArkUI (`XComponent`
native window presentation, vsync, IME, and accessibility). Pages present on Vulkan; a resize
reaches the swapchain at the next frame. CPU frames go into the native window's own buffers.
On Vulkan a video frame is drawn from the decoder's image into an `OH_NativeBuffer` in a
private EGL context and imported through `VK_OHOS_external_memory`. HarmonyOS surfaces
retain their last rendered frame while hidden.

### Windows

Windows runs each GPU page on its own UI thread, as a WebView2 page runs, with
a parent window from the host's native-view host and a child content window
inside it (`lingxia-view-windows` and the Windows FFI bridge in `lingxia`).
The page registers under its webtag as native content, so the host's
WebView lookup returns it and the host presents, moves, hides and
reparents it exactly as a WebView; a call that only a WebView2 controller
supports is a no-op for it.

- The swap chain is bound to the content window: release the presenter before
  that window is destroyed, including when a host destroys the window holding
  it (`WM_DESTROY`), and wait out an attach still running on the render
  thread. A swap chain made for a window that is gone poisons the shared GPU
  context for every page.
- Touch arrives as `WM_POINTER` (and the registered `LingXiaViewTouch` message
  automation posts); text input runs through IMM32 against the page's editor
  mirror.
- Press and focus-ring feedback are drawn into the frame, because a window over
  the swap chain cannot blend; recovery chrome is a native child panel.
- UI Automation answers `WM_GETOBJECT` with a fragment tree over the semantic
  projection. UIA may call from any thread: providers hold only the window and
  a node id and reach the page with a message sent to its thread.
- **Cross-adapter contract rule**: every change to the adapter traits,
  host events, the player interface, recovery kinds, or WebView mounts must also update
  `lingxia-view-windows` and the Windows FFI bridge (`cargo check -p lingxia-view-windows`).

A texture whose pixels do not start with a clear pass (an upload, a copy, a resolve, anything a
page makes) goes through `renderer::gpu::create_texture`, the terminal's included. Intel's
Direct3D 12 drivers show stale colours in its transparent blocks otherwise.

## Hidden pages and returns

A hidden GPU page is frozen: no frames, input or semantics.
It gives up the textures only a new frame draws with (`release_transient`), and its render targets
too where it keeps its surface (`trim`); a shown page that goes on drawing gives up textures it has
not used for 120 frames. While an overlay's glass still shows a hidden page, its trim waits
(`beneath::trim`).
The lxapp's surface retention policy decides whether it also keeps its surface, which holds
its last frame (~32 MB each at 1080×2504):

| Page | Keeps its surface |
| --- | --- |
| Tab page of the shown app | yes, except under memory pressure: a tab bar is cycled and would defeat a smaller recency cap |
| Just under the top of the shown app's stack | always, even under memory pressure: a back gesture reveals it |
| Other hidden pages on a stack | the three most recently shown |
| Off the stack | never |

Memory pressure releases every surface but the revealing page's.
On HarmonyOS, backgrounding queues a trim of transient caches and shared renderer
scratch space on the render thread. The page retention policy stays in effect.
A page under another lxapp counts as hidden. Its frames and canvas loop stop.

A CPU page drops its pixels when hidden or under memory pressure but keeps the
display list they showed: shown again with a list that diffs as unchanged, while
its window has not been lost, it draws and presents nothing, and a screenshot
paints the list again.

A kept page shows at once only when its last frame is still current; a
hidden page whose target or environment changed renders one catch-up frame as
background work. Otherwise the outgoing page stays on screen, frozen, until
the incoming one presents: at most 300 ms when its surface still holds a stale
frame; a first visit or a recreated surface waits for its first frame (a 2 s
watchdog, paused while the window is hidden, logs one that never does).
A first visit's frame whose root is `aria-busy` (a skeleton) does not reveal
it: it waits for one that is not, up to `BUSY_HOLD` (500 ms) from the reveal,
then shows the skeleton (`lastReveal.reason` `busy`). Without it a page whose
data comes in a few hundred milliseconds flashes its skeleton; only a first
visit holds, since a returning page's busy frame is what it last showed.
Hosts run this through `ViewHost::reveal` and `revealed`: the incoming page
renders unseen while the outgoing one keeps the screen and the input (Android
off screen, Apple beneath it, never at alpha 0: a layer that is not composited
does not get its drawables back), and `revealed` retires the outgoing page. A
host that mounts the new page at once shows its bare canvas, then its skeleton.
Windows keeps its one-pixel clip over the outgoing page until `revealed`, first
visits and returns alike, so it shows on the core's deadlines like the others.
A first visit revealed past the watchdog with nothing drawn keeps the clip, so
the outgoing page stays, until its first frame, its recovery panel, or 6 s past
the watchdog. A navigation slide holds its snapshot at most 1 s; while the
incoming page has not drawn, the host paints the content area beneath in that
page's canvas (from `host_chrome`), so an early slide uncovers the canvas, as
on the hosts that mount at once. Elsewhere a page revealed with nothing drawn is
shown blank: the core reports how long through `HostEvents::blank_shown` (over
`BLANK_TOLERANCE`, 50 ms), which a running test records as a `blank_page` event.

Returning to a kept page shows its last frame at once, then the new one, never
black or the bare canvas:

- Where the surface keeps that frame while hidden (Harmony's window, Android's
  retained layer) the surface itself shows it.
- Windows clips a returning page to one pixel until it presents (up to the
  300 ms deadline) and leaves the page it replaces on screen meanwhile, since an owned
  child window is shown before its swap chain is known to hold this page's
  frame at the current geometry.
- Where the surface cannot keep the frame (an Apple page out of its window,
  Android after `TRIM_MEMORY`, any host whose surfaces go with screen-off or
  the background) the host view reads the last frame back before trimming or
  suspending and shows that snapshot over the surface until a frame presents
  at the current size.
- Apple trims a page leaving its window instead of suspending it: the surface
  stays, parked at 1×1, with scene and image caches; targets and depth go.

A host showing a cover tells the view host; the core asks for a frame and
tells the host to uncover on the first one that reaches the screen at the
current size (a held frame does not). A page released by retention drops its
cover. Input during a cover reaches the kept scene, which has the cover's
layout; a page that changed while hidden is hit at its new layout before the
cover comes off. The reveal metrics carry `covers`, `snapshotShown` and
`lastCoverMs`, and the `cover`, `present` and `uncover` debug lines are the
presentation log: on a return, the cover never comes off before a frame at the
current size is shown.

## Timers and `closeAfterMs`

The View keeps its timers; `ViewHost` keeps one stopwatch of the page's shown time
and at most one armed wake, for the earliest due the View reported. The stopwatch
runs only while the page is visible, its window watched, not parked and not
`still`; a pause keeps what was counted, and load or park resets it to zero. Every
worker job sets the shown time first and takes the reported due after, so View
code always reads one consistent time. A due wake runs the turn as an activation,
in order with input; a wake from before a pause, a swap or a reset carries a stale
serial and does nothing. A hot swap into a new isolate drops the armed wake with the
old one (one in place keeps it), and toast deadlines carry their isolate, so tokens a
new isolate reuses are never hit.
`advanceTime` (still pages only) steps each due time in order, waiting for the
frame a changed step renders, and answers after the last; over `timerRuns` it fails.

A `closeAfterMs` countdown counts under the same conditions and stops while a press,
a resting pointer, or keyboard or assistive focus is on or inside the popover. It is
never shorter than the platform's reading-time setting, read when the page shows:
Android's recommended accessibility timeout (API 29+), Windows's
`SPI_GETMESSAGEDURATION`. Apple and HarmonyOS expose no such setting to apps.

## Verification

- `cargo test -p lingxia-view` covers layout through session behavior with real JS.
- `npm test --workspace @lingxia/view` covers authoring through resources; the contract generator's `--check` mode covers drift.
- Android unit tests run the JNI adapter against the host-built `lingxia-view-android` cdylib.
- Device probes and renderer fixtures live in the Android SDK's GPU test suite.
  CPU and unit evidence is not device evidence; say which one a change has.
