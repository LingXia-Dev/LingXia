---
title: The two commands
description: What lingxia and lxdev do, and the handful of commands you use every day.
---

LingXia installs two commands. **`lingxia`** works on your project. **`lxdev`** talks to the app while it runs.

## Every day

| To | Run |
|---|---|
| Start the app | `lingxia dev` |
| Find mistakes | `lingxia check` |
| Read the logs | `lxdev logs -f` |
| Run the tests | `lxdev test` |

## Now and then

| To | Run |
|---|---|
| Create a project | `lingxia new` |
| See what your computer is missing | `lingxia doctor` |
| Build an installer | `lingxia package -p ios` |
| Publish an update | `lingxia publish` |
| Move the project to a newer version | `lingxia upgrade` |
| Install a build on a phone | `lingxia device install` |

`lingxia new` without `-y` asks you what you want, which is a good way to see the choices.

## Look things up

You can stay in the terminal:

```bash
lingxia api lx.nav.go             # a call, a type, or just words
lingxia ui search "date picker"   # a component, by what it looks like
lingxia ui info DateInput         # its import and props
```

## Look into the running app

| Command | Shows or changes |
|---|---|
| `lxdev status` | Which apps are running |
| `lxdev page` | The page: what is on it, taps, typing, screenshots |
| `lxdev app` | Navigation, restart, Logic |
| `lxdev network`, `lxdev mock` | Requests, and who answers them |
| `lxdev simulate` | Device, language, dark mode, text size |
| `lxdev sensors` | Tilt, turn and shake the phone |
| `lxdev host` | Windows, toasts and dialogs |
| `lxdev browser` | The in-app browser |
| `lxdev desktop` | The computer outside your app |

## All the options

Every command explains itself, and matches the version you have:

```bash
lingxia dev --help
lxdev page screenshot --help
```
