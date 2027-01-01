# The LingXia Terminal

LingXia includes a native terminal surface for macOS and Windows. A terminal
can be the product's main workspace or an aside docked above or below another
surface. It is enabled with `capabilities.terminal: true` and declared with
`native: terminal`, and needs the GPU renderer: an app built with `macos.gpu: false` or
`windows.gpu: false` has none. See [App Project Configuration](./skill/app/project.md#terminal-and-browser-mains).

The terminal is implemented as one shared Rust engine over the platform PTY
(`portable-pty` + `alacritty_terminal`). The macOS and Windows hosts supply the
native view, keyboard and IME input, font shaping, and GPU renderer. There is
no selectable terminal backend in `lingxia.yaml`.

## Current capabilities

- Starts the user's interactive shell without modifying its startup files.
- New tabs and splits inherit the focused session's current directory when it
  can be resolved.
- Supports true color, the 256-color palette, common SGR text styles, wide and
  combining characters, emoji, font fallback, ligatures, selection, clipboard,
  IME, alternate-screen applications, and application-aware wheel input.
- Supports multiple terminal workspaces. Each workspace has tabs and a
  four-direction split-pane tree; panes can be focused, resized, closed, and
  tabs can be renamed and dragged to another place. An aside terminal can expand to the full content area;
  one split pane can temporarily fill its tab. When several panes are open,
  the pane drag affordance includes a close action.
- **Find...** in the terminal context menu (or Command-F on macOS and
  Ctrl-Shift-F on Windows) searches retained scrollback. The search bar supports case matching,
  whole-word matching, regular expressions, previous/next navigation, and visible
  match highlights.
- Speaks the Kitty keyboard protocol, so a program can tell Shift+Enter from
  Enter, Ctrl+I from Tab, and a key press from its release.
- Knows where each command starts and ends in bash, zsh, fish and PowerShell.
  Shortcuts jump between commands, the context menu copies the last command's
  output, and a mark beside the prompt is red for a command that failed.
- Shows on a tab what its programs are doing: working, finished, failed or
  waiting for the user. Programs say so with OSC 9;4, OSC 7501, a bell or a
  notification.
- Notifies through the system when a program asks for it and the user is
  elsewhere, if the host has `capabilities.notifications` and does not show
  notifications itself. A setting adds commands that ran ten seconds or more.
- Opens a tab with any installed shell: those in `/etc/shells`, or on Windows
  PowerShell, Command Prompt, Git Bash and the WSL distributions.
- Can open with the tabs, panes, directories and plain text it had when the app
  quit. Programs do not go on running. A terminal is recognized by the `key` it
  was opened with; of those without one only the first comes back.
- Selects text by cells, words or lines, and a block of columns when dragging
  with Option or Alt; or with the keyboard, in the [copy mode](#shortcuts).
- Inserts the quoted path of a file dropped on it, or dropped text.
- On macOS, keeps other apps from reading the keys while a program asks for a
  password.
- Asks before closing a pane whose program is still running.
- Exposes its text to screen readers.
- Tells the host about notifications, finished commands and program states, and
  lets it choose what a new terminal runs; see
  [Terminal hooks](./skill/native/development.md#terminal-hooks).
- Uses a generation-and-damage frame contract, so an unchanged terminal does
  not repaint and a changed frame identifies the rows that need updating.

## Inline images

macOS and Windows show static images by the Kitty graphics protocol, Sixel and
iTerm2's inline images (PNG, JPEG and the first frame of a GIF). By Kitty's,
terminal applications can transmit direct PNG, RGB, or RGBA payloads (including
chunked and zlib-compressed payloads), query support, create cell-anchored
placements, and delete placements or image data. Placements follow the visible
viewport and alternate-screen state. Clicking a displayed image opens a
resizable native preview window.

The shared engine keeps decoded images and placements in a separate,
generation-based snapshot beside the character-cell frame. Image bytes are
therefore transferred to the host only when image state changes, not copied
once per cell or once per quiet render poll. Per-session transfer, decoded-byte,
dimension, image-count, and placement-count limits bound untrusted payloads.

Both desktop renderers consume the shared image snapshot; macOS uses Metal and
Windows uses the terminal's D3D11 surface. Clicking a visible placement opens
a resizable, aspect-fit native preview on either desktop. The Microsoft ConPTY
redistributable is not bundled into Windows applications. On Windows, Terminal
Settings shows an Inline images switch. Enabling it downloads the fixed package
with `lx.downloadFile`, displays transfer progress, and hands the temporary file
to the restricted native terminal API. The native layer verifies the package
and selected binaries by SHA-256 before installing them under the host's app
state directory. Disabling stops selecting that cached runtime without deleting
it; new tabs and panes pick up either change immediately. While it is off,
terminals skip images: the ConPTY of Windows itself does not carry them.

A pasted or uploaded image is only displayed when the terminal application
emits one of these; the clipboard action itself is not an inline-image
protocol. Animation, file/shared-memory transport, negative-z compositing behind terminal text, and
persistence into restored scrollback are also not supported in this milestone.

Prompt and TUI icons such as Powerline and Nerd Font symbols do not need an
image protocol. They are Unicode characters (usually private-use code points)
and follow the normal font fallback, shaping, glyph-atlas, and cell-rendering
path. A graphics protocol is needed only when a terminal application sends
actual raster image data. Both LingXia renderers draw box-drawing characters,
block elements, and the four common Powerline separators as cell-sized
procedural glyphs. Other Nerd Font symbols require a matching installed font
and are not guaranteed by the runtime today.

The cross-platform implementation path is:

1. The shared Rust Kitty parser, image store, placement model, limits, pixel
   resize data, and generation snapshot are platform-neutral.
2. macOS composites the static placements with its Metal-backed terminal view.
3. Windows composites the same snapshot through D3D11 without a second protocol
   parser or platform-specific image state; both desktop surfaces own their
   native click preview.
4. Sixel and iTerm2 pictures are input adapters onto the same image store and
   placement model.

## Settings

Enabling the terminal supplies runtime defaults; the host supplies the settings
screen itself through `terminal.settings` in `lingxia.yaml`, an lxapp with appId
`app.lingxia.terminal-settings`. The showcase's demo
(`examples/lingxia-showcase/terminal-settings`) controls:

- the color scheme for the product's current light or dark appearance;
- whether text too close in color to its background is made readable;
- installed monospaced font family, font size, line height, and ligatures;
- cursor shape and blinking, scrollback length, and whether selecting text
  copies it;
- which notifications the system shows, and whether the bell is heard;
- whether tabs come back after a restart, which stores their text on the device
  until then;
- on macOS, whether Option sends Alt instead of typing its characters;
- color-scheme file import and reset to framework defaults;
- on Windows, the inline-image console runtime.

The `terminal:` section of `lingxia.yaml` only names the settings lxapp;
product-level YAML enables and places the surface, while user-facing settings
live in app state.

### Shortcuts

| Action | macOS | Windows |
| --- | --- | --- |
| `newTab` | Cmd+T | Ctrl+Shift+T |
| `closePane` | Cmd+W | Ctrl+Shift+W |
| `nextTab` / `previousTab` | Cmd+Shift+] / Cmd+Shift+[ | Ctrl+Tab / Ctrl+Shift+Tab |
| `tab1` … `tab8` / `lastTab` | Cmd+1 … Cmd+8 / Cmd+9 | Ctrl+Alt+1 … Ctrl+Alt+8 / Ctrl+Alt+9 |
| `moveTabLeft` / `moveTabRight` | Cmd+Shift+Left / Cmd+Shift+Right | |
| `splitRight` / `splitDown` | Cmd+D / Cmd+Shift+D | Alt+Shift+= / Alt+Shift+- |
| `focusPaneLeft`, `…Right`, `…Up`, `…Down` | Cmd+Alt+arrow | Ctrl+Alt+arrow |
| `resizePaneLeft`, `…Right`, `…Up`, `…Down` | Cmd+Ctrl+arrow | Alt+Shift+arrow |
| `zoomPane` | Cmd+Shift+Enter | Ctrl+Shift+Enter |
| `find` | Cmd+F | Ctrl+Shift+F |
| `previousCommand` / `nextCommand` | Cmd+Up / Cmd+Down | Ctrl+Shift+Up / Ctrl+Shift+Down |
| `copyCommandOutput` | Cmd+Shift+C | Ctrl+Shift+O |
| `selectAll` | Cmd+A | Ctrl+Shift+A |
| `copyMode` | Cmd+Shift+Space | Ctrl+Shift+Space |
| `openHistory` | Cmd+Shift+S | Ctrl+Shift+S |
| `scrollPageUp` / `scrollPageDown` | Cmd+PageUp / Cmd+PageDown | Ctrl+Shift+PageUp / Ctrl+Shift+PageDown |
| `scrollToTop` / `scrollToBottom` | Cmd+Home / Cmd+End | Ctrl+Shift+Home / Ctrl+Shift+End |
| `clear` | Cmd+K | Ctrl+Shift+K |
| `increaseFontSize` / `decreaseFontSize` / `resetFontSize` | Cmd+= / Cmd+- / Cmd+0 | Ctrl+= / Ctrl+- / Ctrl+0 |
| `reset`, `restartShell` | | |

The size keys change the text of every terminal until the app quits; the
configured size stays as it is. `clear` drops the history and all above the
prompt. `reset` also undoes what a program left behind, such as colors or a
hidden cursor, and lets the program go on; `restartShell` ends it.

`copyMode` selects text with the keyboard. Arrows or `h` `j` `k` `l` move, as do
`w` `b` `e` by words, `0` `^` `$` in the line, `g` `G` `H` `M` `L`, PageUp and
PageDown, and Ctrl+`u` `d` `b` `f`. `v` or Space starts a selection, `V` one of
lines, Ctrl+`v` a block, and `o` goes to its other end. `y` or Enter copies it and
`q` or Escape leaves. `openHistory` opens all the text in the system's text editor.

`keyboard.shortcuts` in the settings changes them, such as
`{ "newTab": "ctrl+t" }`; an empty string turns one off. `shell.program` and
`shell.args` replace the user's shell in new terminals.

LingXia does not bundle a font. The default candidate order is JetBrains Mono,
SF Mono, Cascadia Code, Menlo, and Consolas; the first installed monospaced
family wins, otherwise the host falls back to an installed monospaced font.

The built-in choices are Default Dark, Default Light, Dim, and High Contrast.
System mode selects the configured light or dark scheme from the OS appearance.
Imports accept Windows Terminal-shaped JSON and Xresources/kitty-style
`name: value` text and make the imported scheme available to that product.

User overrides are stored as `terminal.json` in the product's app-state
directory, and imported schemes are stored under its `themes/` directory. A
missing file uses defaults. A malformed or invalid file is reported and
ignored so it cannot prevent the terminal from opening. Accepted settings are
applied to open terminal surfaces, including the surrounding terminal chrome.

## Native rendering

- macOS shapes text with CoreText and renders the grid through Metal.
- Windows shapes text with DirectWrite and renders through D3D11/DirectComposition.

The shared engine owns PTY transport, escape-sequence semantics, the grid,
scrollback, and renderer-facing frames. Platform code owns font discovery and
fallback, input methods, accessibility integration, and native presentation.
