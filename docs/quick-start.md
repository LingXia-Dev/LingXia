# Quick Start

The fastest path from zero to a running LingXia app.

This guide is the human onramp — toolchains, CLI install, your first project. If you'd rather have your AI coding assistant walk you through the framework, jump to [§5 Working with an AI assistant](#5-working-with-an-ai-assistant) — LingXia ships a markdown skill that agent tools such as Claude Code, OpenAI Codex CLI, and Cursor can consume.

---

## 1. Prerequisites

Core tools (always needed):

- **Node.js** 22.12 or later

Platform toolchains — install only the ones you target:

| Target | Toolchain |
|---|---|
| Android | Android SDK + NDK (command-line tools), JDK |
| iOS / macOS | Xcode on a macOS host |
| Harmony | Harmony command-line tools SDK |
| Windows native host app | Rust + MSVC Build Tools / Visual Studio, and LLVM (`winget install LLVM.LLVM`), on Windows |

If you'll write Rust native code (custom host APIs, native-only host), also install a **Rust** toolchain via [rustup](https://rustup.rs).

### Android command-line tools (one-time)

Download: https://developer.android.com/studio#command-tools

```bash
export ANDROID_SDK_ROOT=$HOME/android-sdk
export ANDROID_NDK_ROOT=$ANDROID_SDK_ROOT/ndk/28.2.13676358

$ANDROID_SDK_ROOT/cmdline-tools/latest/bin/sdkmanager --install \
  "build-tools;35.0.0" \
  "platform-tools" \
  "platforms;android-36" \
  "ndk;28.2.13676358"
```

Add the exports to your shell profile so every session has them.

### Harmony command-line tools (one-time)

Download: https://developer.huawei.com/consumer/en/download/command-line-tools-for-hmos

```bash
export OHOS_NDK_HOME=$HOME/OpenHarmony/command-line-tools/sdk/default/openharmony
```

---

## 2. Install the LingXia CLI

**macOS / Linux** (or Git Bash, MSYS, Cygwin on Windows):

```bash
curl -fsSL https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.sh | sh
lingxia version
```

**Windows PowerShell:**

```powershell
irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex
lingxia version
```

Both installers drop the binary in `~/.local/bin` (`%USERPROFILE%\.local\bin`
on Windows). The PowerShell installer adds that directory to your user `PATH`
automatically; open a new terminal afterward so the change is picked up.
`install.sh` does not edit your profile; if `~/.local/bin` isn't already on
`PATH` it prints the `export PATH=...` line to add to your shell profile.
`LINGXIA_VERSION` picks a release (`0.33.2`) or a line (`0.33`, its newest
patch); a version already installed is left alone unless `LINGXIA_FORCE=1`.

The CLI updates itself to new patches of its line. A new line installs only
with `lingxia upgrade`. Each project also names its line in `.lingxia-version`
(written by `lingxia new`): run in that project, `lingxia` and `lxdev` use that
line's newest patch, installed on first use, so upgrading the global CLI never
moves a project. `lingxia upgrade` inside a project moves it, after a prompt.

---

## 3. Verify your environment

```bash
lingxia doctor
```

Scope checks to one platform:

```bash
lingxia doctor --platform android
```

Fix anything reported as **fail** before moving on.

---

## 4. Create your first project

LingXia has two project shapes. Pick one:

### Standalone lxapp (page-based mini-app)

```bash
lingxia new my-lxapp -t lxapp -y
cd my-lxapp
npm install
lingxia dev
```

`lingxia dev` builds the app and launches LingXia Runner on the local desktop
runner platform (macOS or Windows).

The starter page is built from Liuli (`@liulidesign/core`), LingXia's component
library. To add a whole page of a common shape, list the patterns and scaffold one:

```bash
lingxia ui patterns                 # settings, sign-in, dashboard, list-detail, chat, ...
lingxia ui scaffold settings prefs  # pages/prefs/ with its messages and tests
```

### Native host app (Android / iOS / macOS / Harmony / Windows)

```bash
lingxia new my-app -t native-app -p macos --package-id com.example.myapp -y
cd my-app
lingxia dev
```

`-p` accepts a comma-separated list: `-p android,ios,macos,harmony,windows` or
`-p all`.

---

## 5. Working with an AI assistant

The deep reference for LingXia lives as a portable markdown skill. It documents the decision tree (lxapp vs. host app), every CLI command, page authoring, native components, the `lx.*` Logic API, the Rust native surface, and the bridge mechanics — organized so an AI agent can route to the right section instead of reading everything at once.

The skill ships inside the CLI, so an installed copy always matches the `lingxia` that wrote it and cannot describe commands that version does not have:

- The installers write it to `~/.agents/skills/lingxia/`, or bring an installed copy up to date; set `LINGXIA_NO_SKILL=1` to skip that.
- `lingxia new` writes it too and points the new project's `AGENTS.md` at it.
- `lingxia skill install` writes it for a project you cloned. It never edits the project; when the project's `AGENTS.md` pointer is out of date it prints the replacement block.
- Every later `lingxia` command compares the installed copy with the one it carries and rewrites it when they differ — including after `lingxia upgrade`, and including a CLI you built yourself with edited docs.
- `lingxia version --verbose` prints where it is and whether it is in sync.

The content is plain markdown with a `SKILL.md` entrypoint and relative reference files.
Agents can follow the project's `AGENTS.md` pointer; for tools that require explicit
skill registration, add `~/.agents/skills/lingxia/` in their skill settings.
When Claude Code is installed, `~/.claude/skills/lingxia/` is a link to that
copy (an older CLI-written copy there is replaced by the link).

You can browse the same content in this repo at [`docs/skill/SKILL.md`](./skill/SKILL.md) without installing anything.

### Topic shortcuts

- Page authoring (`definePage`, lifecycle, navigation): [`docs/skill/lxapp/guide.md`](./skill/lxapp/guide.md)
- GPU View authoring: [`docs/skill/lxapp/view/authoring.md`](./skill/lxapp/view/authoring.md)
- WebView pages (React/HTML): [`docs/skill/lxapp/webview/guide.md`](./skill/lxapp/webview/guide.md)
- Logic runtime and typings: [`docs/skill/lxapp/core.md`](./skill/lxapp/core.md)
- Bridge mechanics (page state, stream, channel): [`docs/skill/lxapp/bridge.md`](./skill/lxapp/bridge.md)
- Host project (`lingxia.yaml`, macOS App UI): [`docs/skill/app/project.md`](./skill/app/project.md)
- Native Rust (`#[lingxia::native]`, `HostAddon`): [`docs/skill/native/development.md`](./skill/native/development.md)
- Every CLI command: [`docs/skill/cli/lingxia.md`](./skill/cli/lingxia.md)
- Using the built-in terminal (surface, fonts, themes): [`docs/terminal.md`](./terminal.md)
