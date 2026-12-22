# LingXia 0.32.1 (preview)

**This is a preview release**: the CLI and the Runner only. The npm packages
stay at 0.32.0, which the CLI's `~0.32.0` range accepts; host-app projects
(`lingxia.yaml`) keep building with the 0.30.1 CLI.

## Install

It is marked as a pre-release, so it installs only by name.

```bash
curl -fsSL https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.sh | LINGXIA_VERSION=0.32.1 sh
```

```powershell
$env:LINGXIA_VERSION = "0.32.1"; irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex
```

## Runtime

- `lx.audio`: players, short sounds, the output route and live playback state
  from Logic, on Android, Apple, HarmonyOS and Windows. A GPU `<video>` yields
  and takes back audio focus with it. Its types ship with the next
  `@lingxia/logic`; 0.32.0's do not declare it.
- Managed storage no longer evicts `userdata` and writes files atomically.

## Runner

- macOS desktop preset: an app reopened in place (`lxdev test --profile`, a
  restart) showed a blank page and failed with `E_PAGE_NOT_READY: no presented
  frame`. It now shows its page.
- The phone navbar's back and home icons are drawn at the iOS size.
