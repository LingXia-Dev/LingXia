<p align="center">
  <img src="design/banner/banner.png" alt="LingXia — one runtime, every platform" />
</p>

<p align="center">
  /lɪŋ ʃiə/ - Cross-platform app runtime for lxapps, native host apps, and Rust extensions
</p>

<p align="center">
  <a href="https://github.com/LingXia-Dev/LingXia/actions/workflows/ci.yml"><img src="https://github.com/LingXia-Dev/LingXia/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
</p>

<p align="center">
  <a href="docs/quick-start.md">Quick Start</a> &middot;
  <a href="docs/skill/SKILL.md">AI Skill</a> &middot;
  <a href="docs/skill/lxapp/guide.md">LxApp Guide</a> &middot;
  <a href="docs/skill/app/project.md">Host Apps</a> &middot;
  <a href="docs/skill/cli/lingxia.md">CLI Reference</a>
</p>

---

LingXia is a cross-platform app framework for building **standalone lxapps** and **native host apps** on Android, iOS, macOS, HarmonyOS, and Windows.

An lxapp is a page-based mini-app with a strict split between:

| Layer | Runs in | Owns |
|---|---|---|
| **View** | Native renderer (GPU, or CPU — common on Android), or a WebView | TSX GPU Views (default), or React/HTML pages |
| **Logic** | Native JavaScript runtime or Rust host code | state, business logic, platform API calls |
| **Bridge** | Rust runtime | Page state, streams, channels, and native calls |

This keeps UI rendering separate from business work. View code renders; Logic code owns state and platform APIs; the bridge moves data and events between them.

The default [GPU View](docs/skill/lxapp/view/authoring.md) path compiles TSX and a
validated Tailwind subset to native rendering while retaining the same Logic
bridge and host-owned navbar/tabbar.
[The showcase](examples/lingxia-showcase/README.md) is built on it and documents
its build and checks.

## What You Build

| Shape | Use when | Starting point |
|---|---|---|
| **Standalone lxapp** | You are building pages that run inside any LingXia host. | `lingxia new my-lxapp -t lxapp -y` |
| **Native host app** | You need an installable Android, iOS, macOS, Harmony, or Windows app embedding one or more lxapps. | `lingxia new my-app -t native-app -p macos --package-id com.example.myapp -y` |
| **Rust native extension** | You need host APIs, background services, native file/media integration, or Rust-owned app logic. | `#[lingxia::native]` plus `HostAddon` |

## Quick Start

Install the CLI.

**macOS** (or Git Bash, MSYS, Cygwin on Windows):

```bash
curl -fsSL https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.sh | sh
lingxia version
```

**Windows PowerShell:**

```powershell
irm https://raw.githubusercontent.com/LingXia-Dev/LingXia/main/install.ps1 | iex
lingxia version
```

Create and run a native host app:

```bash
lingxia new my-app -t native-app -p macos --package-id com.example.myapp -y
cd my-app
lingxia dev
```

Or create a standalone lxapp:

```bash
lingxia new my-lxapp -t lxapp -y
cd my-lxapp
npm install
lingxia dev
```

See [Quick Start](docs/quick-start.md) for Node.js, platform SDK, Android NDK, Harmony, Xcode, and Rust setup notes.

## AI Assistant Skill

LingXia ships an agent-oriented markdown skill inside the CLI. It contains the decision tree, CLI reference, lxapp recipes, native component docs, `lx.*` API map, host project docs, and Rust native development guide.

The installers write the skill to `~/.agents/skills/lingxia/`, or bring an installed copy up to date (`LINGXIA_NO_SKILL=1` skips it); `lingxia new`, `lingxia upgrade` and `lingxia skill install` write it too. Every later `lingxia` command rewrites the skill whenever it differs from the one that CLI carries, so the skill on disk always describes the CLI on this machine.

`lingxia new` also writes a pointer from `<project>/AGENTS.md` to the installed `SKILL.md`. Agents can share that directory; register it in your agent's skill settings if required. When Claude Code is installed, `~/.claude/skills/lingxia` is a link to the same copy, so Claude Code discovers it too.

Browse the source directly at [docs/skill/SKILL.md](docs/skill/SKILL.md) — that directory is what the CLI embeds.

## Documentation

| Need | Doc |
|---|---|
| Install CLI and create the first project | [docs/quick-start.md](docs/quick-start.md) |
| Agent entrypoint and topic router | [docs/skill/SKILL.md](docs/skill/SKILL.md) |
| Page authoring, `definePage`, lifecycle, navigation | [docs/skill/lxapp/guide.md](docs/skill/lxapp/guide.md) |
| GPU View authoring | [docs/skill/lxapp/view/authoring.md](docs/skill/lxapp/view/authoring.md) |
| WebView pages (React/HTML) | [docs/skill/lxapp/webview/guide.md](docs/skill/lxapp/webview/guide.md) |
| Logic-side `lx.*` API surface | [docs/skill/lxapp/core.md](docs/skill/lxapp/core.md) |
| Bridge mechanics: page state, stream, channel | [docs/skill/lxapp/bridge.md](docs/skill/lxapp/bridge.md) |
| Host project config and `lingxia.yaml` | [docs/skill/app/project.md](docs/skill/app/project.md) |
| iOS/macOS SDK embedding | [docs/skill/app/apple-sdk.md](docs/skill/app/apple-sdk.md) |
| Universal links and app links | [docs/skill/app/applinks.md](docs/skill/app/applinks.md) |
| Rust native routes and host addons | [docs/skill/native/development.md](docs/skill/native/development.md) |
| Every CLI command and flag | [docs/skill/cli/lingxia.md](docs/skill/cli/lingxia.md) |

## Packages

| Package | Purpose |
|---|---|
| `@lingxia/view` | GPU View pages: the View runtime, its JSX, the build-time compiler and the Node test host |
| `@lingxia/webview` | WebView pages: the page API, the bridge (`/bridge`), React hooks (`/react`), the View's canvas, the Tailwind role preset |
| `@lingxia/logic` | What Logic imports: `lx`, `definePage`, `defineApp` and every API type |
| `@lingxia/test` | Authoring SDK and clock for lxapp tests run by `lxdev test` |
| `@liulidesign/core` | Liuli (琉璃), the design system for GPU pages, as TSX source components |

## Repository Layout

```text
crates/                  Rust runtime, bridge, lxapp loader, platform abstraction
tools/lingxia-cli/       CLI: new, build, dev, publish, doctor
lingxia-sdk/             Android, Apple, and Harmony native SDKs
packages/                npm packages for View bindings, types, bridge, skill
examples/                Example host apps and lxapps
docs/                    Quick start, skill docs, internal docs
scripts/release/         Release automation
```

## License

[MIT](LICENSE)
