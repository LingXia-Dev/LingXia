# LingXia Runner

The development host that `lingxia dev` launches for standalone lxapp projects
on desktop. The CLI keeps the installed Runner version aligned with its own
version and passes the lxapp path at launch.

| Directory | Contents |
|---|---|
| `macos/` | SwiftPM `LingXia Runner.app` plus its Rust static library (`macos/native`, crate `lingxia-runner-lib`) |
| `windows/` | Rust executable crate for the Windows runner, on top of `crates/lingxia-windows-sdk` |

Platform startup code stays in its platform directory.

Build, install, and release specifics: [macOS](./macos/README.md) ·
[Windows](./windows/README.md).

## Settings

`~/.lingxia/runner/config.toml` is for the provider linked into a Runner. `lingxia dev` reads it and
starts the Runner with it; the Runner reads no file:

```toml
lingxiaId = "<product id>"
lingxiaServer = "https://…"   # else the server of `lingxia account login lingxia`

[env]                         # the provider's environment, passed on as it is
NAME = "value"
```

The first two are named as in `lingxia.yaml` and may be a table with `dev` and `prod`. A variable of
the same name in the shell of `lingxia dev` overrides one in `[env]`.
