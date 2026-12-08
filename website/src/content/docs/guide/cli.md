---
title: CLI
description: What lingxia and lxdev each own, and why --help is the flag reference.
sidebar:
  order: 13
---

LingXia ships two binaries. Learn the split; flags belong to `--help`.

| Binary | Owns | Commands |
|---|---|---|
| `lingxia` | The project: create, run, build, ship | `new`, `dev`, `check`, `build`, `package`, `publish`, `gen`, `clean`; `api`, `ui`, `theme`, `i18n`, `icon`, `template`; `device`; `account`, `store`; `doctor`, `pin`, `upgrade`, `skill`, `version` |
| `lxdev` | A running `lingxia dev` session | `sessions`, `doctor`, `logs`, `test`, `mock`, `network`, `app`, `page`, `host`, `browser`, `device`, `desktop` |

`lingxia dev` builds, installs or launches, and keeps the development session alive. `lxdev` never starts a session: it connects, runs one command, prints the result and exits. A few run until they finish or you stop them: `logs -f`, `test`, `network devtools`.

```bash
lingxia --help
lingxia new --help
lxdev --help
lxdev page --help
lxdev page find --help
```

`lxdev <family> <command> --help` is the version-matched reference for the session you are in. This site does not duplicate those flags.

## Start, take over, stop

```bash
lingxia dev                  # interactive; owns the session in this terminal
lingxia dev --background     # returns once the session is ready
lingxia dev stop             # ends this project's session
```

There is one session per project and platform; running `lingxia dev` again takes it over. Different platforms run side by side. With several live sessions, pass `lxdev --session <name|platform|#> …` before the family name.

## Lookups while you write

```bash
lingxia check                     # every type and authoring error, without building
lingxia api lx.nav.go             # a Logic API member, namespace, type, or words
lingxia ui search "date picker"   # Liuli components by what the user sees
lingxia ui info DateInput         # one component's import and props
```

## Native host mains

```bash
lingxia new my-app -t native-app -p macos,windows -y
lingxia new my-terminal -t native-app --main terminal --control native -y
lingxia new my-browser -t native-app -p windows --main browser --control lxapp -y
```

`--main` and `--control` apply only to native hosts. `--framework react|html` picks a WebView lxapp instead of the GPU View, and `--no-app-service` gives a host lxapp no JS Logic. See [What you build](../what-you-build/) and [Native host apps](../native-host-apps/).

## What to read next

- [Getting started](../getting-started/) — install and create a project
- [Development workflow](../development-workflow/) — reload, drive, and verify
- [Testing](../testing/) — `@lingxia/test` and `lxdev test`
- [Agent control](../agent-control/) — the shipped product's own command line, not `lxdev`
