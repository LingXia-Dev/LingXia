# LingXia 0.31.1 (preview)

**This is a preview release** of the 0.31 line: the CLI, the Runner and the npm
packages, for standalone lxapps. The 0.31 crates and SDKs are not published, so
host-app projects (`lingxia.yaml`) keep building with the 0.30.1 CLI. Moving a
0.30 lxapp is as in the [0.31.0 notes](https://github.com/LingXia-Dev/LingXia/releases/tag/lingxia-cli-v0.31.0).

## Install

It is marked as a pre-release, so it installs only by name.

```bash
curl -fsSL https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.sh | LINGXIA_VERSION=0.31.1 sh
```

```powershell
$env:LINGXIA_VERSION = "0.31.1"; irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex
```

An lxapp on `~0.31.0` picks up the 0.31.1 npm packages on its next `npm install`.

## Pages

- A page's first visit opens on its content. A page marked `<page aria-busy>`
  keeps the previous page on screen for up to 500 ms while its data loads, so
  data that comes fast never flashes a skeleton first.
- On Apple platforms the outgoing page stays on screen and takes input until
  the new page has a frame to show: no blank frame on a page switch.
- Views draw SVG images and `data:` image sources.
- A row that fits its content is as wide as its text, not its flex bases.
- A modal dialog stays on one screen of a dual-screen device.
- Hot View code is compiled between frames, off the frame that needs it.

## Runtime

- A package this runtime cannot read is refused as `appIncompatible` when it
  opens, instead of failing later.
- The Runner opens a second lxapp's window where the first one stood.
- Windows: multi-monitor layouts and per-monitor DPI changes.

## Tests and `lxdev`

- **Breaking:** `lxdev` commands are reorganized with no aliases: `lxdev page`
  is top level, every command shares one output format and one set of exit
  codes. `lxdev --help` lists the new names.
- **Breaking:** the test API's page and window targets are `PageRef`,
  `AsideSlot` and `HostWindowTarget`.
- New in `@lingxia/test`: `view.tap`, `feedback.state`, answering system dialogs
  (`pick.media`, `pick.code` and others) from a spec, and `view.metrics`.
- `lxdev test` keeps source text out of the bundle it sends to the device.

## Types

- `lx.app.t` takes a plain message key with one argument while keeping strict
  ICU argument checks for the rest.
