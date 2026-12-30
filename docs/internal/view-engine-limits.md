_Generated from the View schema (`schema.json`) and the compiler; do not edit._

# View engine limits

Wire and renderer bounds behind the public [limits](../view/reference/limits.md): they keep a frame
decodable and its GPU memory bounded, and page code cannot act on them.

| Limit | Value | Meaning |
| --- | --- | --- |
| `decodedImageBytes` | 100663296 (96 MiB) | Decoded-image cache shared by every page; it evicts, never fails. |
| `evalBudgetDebugMultiplier` | 8 | Multiplier on that budget in unoptimized (debug) builds. |
| `evalWarmupMultiplier` | 2 | Budget multiple for a module's first render after it loads, reloads or is hot-swapped (that render also warms the engine), and for the render an appearance, language, text-size or size-class change causes, which runs the whole page again. |
| `evalLimitMs` | 3000 | CPU time at which any render or callback is interrupted (ten times that in wall time for a hang) and the page fails with VIEW_TIMEOUT; scaled like `evalBudgetMs` in debug builds. It only catches runaway scripts, so a slow device running a long render keeps the page. |
| `inputRequestBytes` | 524288 (512 KiB) | One input-method request from the platform, as UTF-8 JSON. |
| `pasteRequestBytes` | 6291456 (6 MiB) | One paste request from the platform, its text and HTML as UTF-8 JSON. |
| `inputBatchEdits` | 64 | Edits in one input-method batch. |
| `clipboardItems` | 128 | Clipboard items one paste reads. |
| `wireValues` | 100000 | Values in one encoded frame, counting every element of a nested array and every key of a nested object. |
| `shadowMaskBytes` | 16777216 (16 MiB) | Blurred shadow masks one frame rasterizes; a mask past what is left is drawn at a coarser scale, never refused. |
| `compositeFrames` | 6 | Frame-sized working surfaces nested opacity, clip and backdrop layers may hold at once (at least 64 MiB); past it the deepest groups flatten. |
| `leaseFrames` | 6 | Frame-sized GPU textures a page may hold at once across prepared frames and kept animation layers (at least 64 MiB, under `compositeBytes`); past it the frame draws without the kept layer. |
| `compositeBytes` | 268435456 (256 MiB) | Absolute ceiling on those working surfaces, for very large windows. |
| `outlineGlyphs` | 4096 | Glyphs the platform outlines (Apple's PingFang UI faces) in one frame, each filled as a path; past it frames slow down. |
| `ghosts` | 64 | Removed elements still drawing their exit at once; past it further removals vanish at once. |
| `layoutMotions` | 256 | Elements moving to a new layout position under `transition-layout` at once; past it further moves land at once. |

Wire ABI: 8. Highest field id: 306.

A graphics driver that crashes while the adapters are listed is not caught: wgpu asks each driver what it
can do then, before one is chosen and put on record.

## Dev-session globals

An isolate created while a `lingxia dev` session is attached also has these globals. They exist only
there; a page must not depend on them, and production isolates are created without them.

- `__lingxiaClock()`: microseconds, as a number, since the first dev-session isolate of the process
  was created, for timing View code on a device.
- `__lingxiaClock.phases = true` opts the page into eval-phase totals: the runtime times its render
  phases with the clock and reports them in the frame metrics (`viewPhases`). Off, a span costs one
  property read.
- `__lingxiaWarn(message)`: the runtime's dev diagnostics (`VIEW_COMPAT`, `VIEW_INPUT`, style clamps). The
  host logs them with the frame's budget warnings; at most 32 wait between collections.
