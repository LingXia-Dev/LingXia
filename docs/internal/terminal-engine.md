# Terminal Engine and Configuration

> **Audience**: framework developers and maintainers working on `lingxia-terminal`,
> `lingxia-terminal-config`, the `lingxia::terminal` facade, terminal settings control routes, or
> the macOS/Windows native GPU terminal views.

## 1. Mental Model

LingXia's terminal is split cleanly into a unified Rust engine + shared GPU renderer core
(`lingxia-terminal`), a non-bricking configuration layer (`lingxia-terminal-config`), and thin
platform hosts (Windows DirectComposition + DirectWrite, macOS `CAMetalLayer` + CoreText).
`lingxia-terminal` owns PTY I/O, VT emulation, Kitty graphics, damage tracking, and the shared
`gpu` module (`sprites`, `atlas`, `scene`, `host`, and the `wgpu` + WGSL instanced quad
`pipeline`). Both Windows (`GpuSurface::from_composition_visual`) and macOS
(`GpuSurface::from_metal_layer` via `lingxia_terminal::gpu::host`) render through this single
shared GPU layer.

```mermaid
flowchart LR
  Shell["Child Shell\n(portable_pty / ConPTY)"] -->|"Bounded reader\n(real PTY backpressure)"| VT["alacritty_terminal + OSC tap\n(DEC 2026 sync, damage, Kitty)"]
  VT -->|"20-byte FrameCell ABI\n+ Kitty snapshots"| GPU["Native GPU Renderers\n(macOS Metal / Windows GPU)"]
  Cfg["terminal.json\n(two-layer config)"] -.->|"Themes / fonts\n(repaint, no reflow)"| VT
```

---

## 2. Single-Path PTY and Emulation Contract

- **Single backend**: `portable_pty` owns PTY/ConPTY transport and child I/O; `alacritty_terminal`
  owns the grid, scrollback, and VT parsing (including DEC 2026 synchronized output).
  `lingxia-terminal` never reads user config files.
- **Registry lock discipline**: session id `0` is the error sentinel. Every API call clones the
  session handle out of the global map before locking the session, and writes clone the writer
  queue handle before dropping the session lock.
- **Backpressure & zombie prevention**:
  - The PTY reader pushes into a bounded channel so a slow consumer applies real kernel PTY
    backpressure to the child process.
  - Writes go through a bounded non-blocking queue so UI threads never stall on a wedged PTY.
  - Dropping a session closes the writer queue, kills the child, and waits on it to prevent zombie
    processes.
- **Shell integration**: injected only when the caller supplies no explicit shell args; scripts
  are staged in a per-process temp directory and never mutate user rc files.
  - The user's startup files run as they would without it. zsh restores `ZDOTDIR` in the staged
    `.zshenv`, before any other file; bash ignores `--rcfile` in a login shell, so the script runs
    the login files itself.
  - The user's prompt commands still see the last command's `$?`.
  - Bash before 4.4, as on macOS, cannot mark where output starts. There `PS1` and `PS2` end with
    an input mark (`B`), and output starts below the line with the last one (`find_output`).
    - The user's `PROMPT_COMMAND` runs inside ours there, before the marks are put back: a failure in
      it sets off neither an ERR trap nor `set -e`, and a `declare` in it is local.
    - A tool that sets its `DEBUG` trap at the first prompt misses the first command.
    - If `PS1` or `PS2` is `readonly`, both are left alone.
    - While a command runs, the pane still looks like one that waits at its prompt.
    - A command of several lines recalled from the history has no output, nor has one longer than
      1000 characters, which that bash takes too long to escape.
    - Nor has one the history joins with `;` if its last line reaches the end of the row.
    - A command that leaves no new entry in the history (`ignoredups`, `HISTSIZE=0`) does not end
      as one: no block, no status.
- **Login shell**: macOS opens one by default, because an app started from the Finder has only the
  system `PATH`.
- **Rows**: selections, images and command blocks are numbered from the session's start. A frame's
  `first_line` converts them to grid rows; it is 0 on the alternate screen.
- **Program requests**: only the focused pane of the frontmost window may set the clipboard (OSC
  52), unless the host's `allow_clipboard_write` hook decides otherwise. Any pane may ask for
  attention with a bell or a notification.
- **Keyboard**: `keyboard.rs` keeps the Kitty keyboard modes and encodes by them. The emulator's own
  support stays off: `alacritty_terminal` 0.26 panics once its mode stack is full. Each screen has
  its own modes, and the end of a command restores those from before it, so a crashed program
  leaves none to the shell.
- **Program status** (OSC 7501): a finished status lasts until the user looks at the pane or types
  in it; a new prompt ends what was still running.
- **Command text** comes from the shell's own `cmdline_url`, never from the screen. Bash leaves out
  a command its history does not keep, which is how users hide secrets.
- **Host hooks**: sessions are opened and closed through `lingxia::terminal::open_session` and
  `close_session`, not the engine's functions, or the host's hooks do not see them. The surfaces
  take events through `take_requests` only, which hands them to the hooks first.
- **Links**: the engine finds the link in a cell and says what it is (`Url` by scheme, `File` by
  extension, `Directory`); what opens it is not its business. `terminal_find_link` reads the
  filesystem on its own thread: never resolve one on a UI thread or under the session lock.
  - A bare name counts only if it exists in the directory its row was printed from. `PlaceLog`
    keeps that per row, from OSC 7 or else the shell process's directory. A row that may belong to
    two directories links only a name one of them has; rows from a remote shell link no paths.
  - Rows are numbered from the session's start (`evicted` + grid line), so the emulator must not
    drop history by itself: `trim_history` enforces the limit within `HISTORY_SLACK`.
  - On Windows only drive paths are touched. A UNC path from terminal output would sign in to the
    server it names.
  - The host decides what is a link: `lingxia::terminal::Links`, sealed at bootstrap. The macOS and
    Windows surfaces show and open only what `is_link` accepts and have no default of their own.
    They look only while Cmd/Ctrl is held, show the target's `label()` before the click, and look
    again when the text under a resting pointer changes.
- **Copy mode** lives in the session (`copy_mode.rs`). The surfaces give it each pressed key before
  anything else would type it, and show what it returns as their own selection.
- **Process inspection & title polling**:
  - Unix inspects foreground process group and cwd via OS process APIs; Windows reads the child
    PEB `CurrentDirectory` via `NtQueryInformationProcess` + `ReadProcessMemory` (assuming matching
    architecture), and finds the foreground program among the shell's descendants in a Toolhelp
    process snapshot, cached for 500 ms.
  - Foreground title lookup is debounced and deliberately excluded from the render-rate frame poll
    so OS process inspection never runs at 60/120 Hz.
- **Windows ConPTY redistributable**: pinned by version with SHA-256 verification for both the
  package and extracted binaries (`conpty.dll` + `OpenConsole.exe`).

---

## 3. Renderer Frame Contract and 20-Byte `FrameCell` ABI

- **Cross-language ABI lock**: `#[repr(C)] FrameCell` has a **20-byte stride** (`fg`, `bg`,
  `underline_color`, `text_offset`, `text_len`, `attrs`, `underline`, `columns`) and a fixed
  `attrs` bitfield (`BOLD`, `ITALIC`, `UNDERLINE`, `STRIKE`, `INVERSE`, `DIM`, `HIDDEN`).
  macOS's Metal renderer mirrors this layout in Swift and asserts `stride == 20` on every poll;
  Windows imports it directly. Changing field order, size, or bit positions breaks macOS.
  - `bg` alpha `0` means default background (enabling pane opacity); `columns == 0` marks a
    wide/ZWJ continuation cell.
- **DEC 2026 & damage resync**:
  - While DEC 2026 synchronized output is active, frame and Kitty image polls report `Unchanged`
    until sync ends or expires.
  - If a renderer's `since_generation` does not match the last published generation, the engine
    forces `full_damage = true` so a newly attached or reset renderer never applies a partial diff
    to an unseen frame.
- **FFI pointer lifetime invariant (macOS)**: the FFI frame view returns pointers into the
  session's last-frame buffer that remain valid **only until the next frame poll on that session
  or session close** — Swift must copy them immediately. Process exit is still reported when
  `changed == false` so an idle shell exiting closes the pane.
- **Symbolic colors**: the grid stores symbolic colors and resolves them at frame time against OSC
  overrides and the active theme, making theme switches cheap full-damage repaints with no reflow.
- **Sideband OSC tap**: raw PTY bytes are tapped alongside VT parsing for OSC 7 (cwd), OSC
  9/99/777 (notifications), OSC 9;4 (progress), OSC 133 (command blocks), Kitty APC `G`, Sixel (DCS `q`) and iTerm2 files (OSC 1337). Only bodies of
  the last three may be long.

---

## 4. Kitty Graphics and Restore Snapshots

### Kitty graphics and Unicode placeholders
- Supports the static-image subset (direct/chunked transmit, place, query, delete; zlib,
  RGBA/RGB/PNG) with hard byte, dimension, image, and placement caps.
- Image snapshots advance on the same DEC 2026 boundary as cell frames. A full
  clear-screen clears physical placements while preserving virtual placements and stored images. A
  resize keeps the main screen's placements by their text and clears the alternate screen's.
- **Unicode placeholder gotcha (`U+10EEEE`)**: placeholder cells encode `image_id` and
  `placement_id` in `fg`/`underline_color` rather than display colors, so frame conversion must
  preserve those raw IDs instead of resolving them through the theme palette.
- **Sixel and iTerm2** pictures become images and placements of the same store, under ids no
  command can name. One goes once later pictures cover it, as frames of a video do, or it would
  stay forever.

### Restore snapshots
- Stores plain-text scrollback only (clipped from the oldest side; no VT modes or alt-screen) and
  replays it into a fresh shell with a `Restored` boundary event.
- **Strict version gate**: `version != 1` is rejected rather than best-effort parsed. Crash-safe
  disk persistence and pane layout belong to `crates/lingxia/src/terminal_sessions.rs`, not
  `lingxia-terminal`. The files hold terminal text, so only the user can read them, and they are
  deleted while the setting is off.
- ConPTY draws from the top of a screen it takes for empty, so on Windows restored text is pushed
  into the history before the shell starts to draw.

---

## 5. Configuration (`terminal.json`) and Control-Surface Boundary

- **Two-layer non-bricking resolution**: framework defaults overlaid with user `terminal.json`.
  Malformed JSON, unknown fields, I/O errors, or out-of-range values never prevent a terminal from
  opening — the loader falls back to defaults and returns a warning.
- **Minimal-diff persistence**: saving writes only keys that differ from defaults (atomically via
  temp file + rename) and **deletes** `terminal.json` when the diff is empty.
- **Separate live generations**: persisted config revisions (for CAS updates) are tracked
  separately from visual-only generations (theme preview, OS appearance) so previews never bump
  persisted revisions.
- **Control-surface rule**: `app.lingxia.terminal-settings` is restricted to host-bundled
  `ControlSurface` sessions on desktop when terminal support is enabled; ordinary apps cannot
  navigate to it, and closing the settings surface automatically releases active theme preview
  leases.
